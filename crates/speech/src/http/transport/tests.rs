//! Le transport sans service en face : où va la clé, ce que les URL et
//! les erreurs en montrent.

use std::time::Duration;

use super::{
    Credential, Endpoint, Error, HeaderValue, SecretString, Service, Transport, Url, status,
};

fn service(credential: Credential) -> Service {
    Service {
        provider: crate::voice::Provider::Other("test".to_owned()),
        api_url: "https://api.example.invalid",
        credential,
        detail: |_| None,
    }
}

fn transport(credential: Credential) -> Result<Transport, Error> {
    let service = service(credential);
    let endpoint = Endpoint::production(&service)?;
    Transport::new(service, endpoint, SecretString::new("sk-hidden-key"))
}

#[test]
fn urls_are_built_under_the_fixed_host_with_escaped_segments() -> Result<(), Error> {
    let transport = transport(Credential::Header("x-key"))?;
    assert_eq!(
        transport.url(&["v1", "voices"], &[]).as_str(),
        "https://api.example.invalid/v1/voices"
    );
    let url = transport.url(
        &["v1", "text-to-speech", "a/b c"],
        &[("output_format", "mp3_44100_128")],
    );
    assert_eq!(
        url.as_str(),
        "https://api.example.invalid/v1/text-to-speech/a%2Fb%20c?output_format=mp3_44100_128"
    );
    assert_eq!(
        transport
            .url(&["v1", "text:synthesize"], &[("languageCode", "sr-RS")])
            .as_str(),
        "https://api.example.invalid/v1/text:synthesize?languageCode=sr-RS"
    );
    Ok(())
}

#[test]
fn the_key_goes_where_the_service_reads_it_and_nowhere_else() -> Result<(), Error> {
    let by_header = transport(Credential::Header("x-key"))?;
    let mut request = by_header
        .client
        .get(by_header.url(&["v1"], &[]))
        .build()
        .map_err(|source| status::transport(&by_header.service, source, Duration::from_secs(1)))?;
    by_header.authenticate(&mut request)?;
    assert_eq!(request.url().as_str(), "https://api.example.invalid/v1");
    let header = request.headers().get("x-key");
    assert_eq!(header.map(HeaderValue::is_sensitive), Some(true));
    assert_eq!(
        header.and_then(|value| value.to_str().ok()),
        Some("sk-hidden-key")
    );

    let by_query = transport(Credential::Query("key"))?;
    let mut request = by_query
        .client
        .get(by_query.url(&["v1"], &[("lang", "sr")]))
        .build()
        .map_err(|source| status::transport(&by_query.service, source, Duration::from_secs(1)))?;
    by_query.authenticate(&mut request)?;
    assert_eq!(
        request.url().as_str(),
        "https://api.example.invalid/v1?lang=sr&key=sk-hidden-key"
    );
    assert!(request.headers().get("key").is_none());
    Ok(())
}

#[test]
fn debug_of_the_transport_masks_the_key() -> Result<(), Error> {
    let transport = transport(Credential::Query("key"))?;
    let shown = format!("{transport:?}");
    assert!(!shown.contains("sk-hidden-key"), "{shown}");
    Ok(())
}

#[test]
fn an_error_that_cites_the_key_is_scrubbed() -> Result<(), Error> {
    let transport = transport(Credential::Query("key"))?;
    let provider = transport.service.provider.clone();
    let cited = Error::ServiceRefused {
        provider: provider.clone(),
        status: 502,
        detail: "GET /v1?key=sk-hidden-key refusé".to_owned(),
    };
    assert_eq!(
        transport.scrub(cited),
        Error::ServiceRefused {
            provider: provider.clone(),
            status: 502,
            detail: "GET /v1?key=[masqué] refusé".to_owned(),
        }
    );
    let unreachable = Error::Unreachable {
        provider: provider.clone(),
        detail: "url (https://h/v1?key=sk-hidden-key)".to_owned(),
    };
    assert_eq!(
        transport.scrub(unreachable),
        Error::Unreachable {
            provider: provider.clone(),
            detail: "url (https://h/v1?key=[masqué])".to_owned(),
        }
    );
    let plain = Error::Unauthorized { provider };
    assert_eq!(transport.scrub(plain.clone()), plain);
    Ok(())
}

#[test]
fn a_network_failure_keeps_the_path_of_the_url_and_drops_its_query() -> Result<(), Error> {
    // Le port 1 de l'hôte local ne répond pas : reqwest échoue avant toute
    // réponse et décrit l'erreur avec l'URL demandée, clé comprise.
    let service = service(Credential::Query("key"));
    let endpoint = Endpoint {
        base_url: Url::parse("http://127.0.0.1:1").map_err(|source| Error::Unreachable {
            provider: service.provider.clone(),
            detail: source.to_string(),
        })?,
        timeout: Duration::from_secs(5),
        max_response_bytes: 1024,
        attempts: 1,
    };
    let transport = Transport::new(service, endpoint, SecretString::new("sk-hidden-key"))?;
    let error = transport.get(&["v1", "text:synthesize"], &[("languageCode", "sr-RS")]);
    let detail = match error {
        Err(Error::Unreachable { detail, .. }) => detail,
        Err(other) => format!("{other:?}"),
        Ok(reply) => format!("réponse de {} octets", reply.body.len()),
    };
    assert!(detail.contains("/v1/text:synthesize"), "{detail}");
    assert!(!detail.contains("sk-hidden-key"), "{detail}");
    assert!(!detail.contains("key="), "{detail}");
    Ok(())
}
