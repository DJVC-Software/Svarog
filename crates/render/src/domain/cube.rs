//! Le jugement d'une LUT `.cube` (SV-446), avant qu'un clip ne la nomme :
//! `lut3d` refuserait au rendu, des minutes plus tard, un fichier mal
//! formé, sans dire au clip lequel.
//!
//! La forme est celle d'Adobe (« Cube LUT Specification 1.0 ») : des mots
//! clés en tête — `TITLE`, `LUT_3D_SIZE N`, `DOMAIN_MIN`, `DOMAIN_MAX` —,
//! des commentaires `#`, puis `N³` lignes de trois nombres. Une LUT 1D
//! (`LUT_1D_SIZE`) n'est pas un look 3D : `lut3d` ne la lit pas, elle est
//! refusée. Un mot clé inconnu en tête est passé, comme ffmpeg le fait.

/// Ce qu'une LUT a de mal formé ; la ligne se compte depuis 1.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CubeDefect {
    /// Aucun `LUT_3D_SIZE` avant les données.
    #[error("aucune taille LUT_3D_SIZE")]
    NoSize,
    /// Une LUT 1D, que `lut3d` ne lit pas.
    #[error("LUT 1D : seule une LUT 3D est un look")]
    OneDimensional,
    /// Une taille hors de `2..=256`, les bornes de `lut3d`.
    #[error("ligne {line} : taille hors de 2 à 256")]
    Size {
        /// La ligne fautive.
        line: usize,
    },
    /// Une ligne de données qui n'est pas trois nombres finis.
    #[error("ligne {line} : trois nombres attendus")]
    Entry {
        /// La ligne fautive.
        line: usize,
    },
    /// Plus ou moins d'entrées que `N³`.
    #[error("{found} entrées pour {expected} attendues")]
    Count {
        /// `N³`.
        expected: usize,
        /// Ce que le fichier porte.
        found: usize,
    },
}

/// Le côté de la LUT que `text` décrit, s'il est bien formé.
///
/// ```
/// use svarog_render::{CubeDefect, check_cube};
///
/// let identity = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
/// assert_eq!(check_cube(identity), Ok(2));
/// assert_eq!(check_cube("LUT_3D_SIZE 2\n0 0 0\n"), Err(CubeDefect::Count { expected: 8, found: 1 }));
/// ```
///
/// # Errors
///
/// Le [`CubeDefect`] de la première faute.
pub fn check_cube(text: &str) -> Result<usize, CubeDefect> {
    let mut declared = None;
    let mut found = 0;
    for (rank, line) in text.lines().enumerate() {
        let line_number = rank + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(|c: char| c.is_ascii_alphabetic()) {
            if found == 0 {
                declared = keyword(line, line_number)?.or(declared);
            }
            continue;
        }
        if declared.is_none() {
            return Err(CubeDefect::NoSize);
        }
        entry(line, line_number)?;
        found += 1;
    }
    let side = declared.ok_or(CubeDefect::NoSize)?;
    let expected = side * side * side;
    if found != expected {
        return Err(CubeDefect::Count { expected, found });
    }
    Ok(side)
}

/// La taille qu'un mot clé de tête donne, s'il en donne une.
fn keyword(line: &str, line_number: usize) -> Result<Option<usize>, CubeDefect> {
    let mut words = line.split_whitespace();
    match words.next() {
        Some("LUT_1D_SIZE") => Err(CubeDefect::OneDimensional),
        Some("LUT_3D_SIZE") => {
            let side = words.next().and_then(|word| word.parse::<usize>().ok());
            match side {
                Some(side) if (2..=256).contains(&side) => Ok(Some(side)),
                _ => Err(CubeDefect::Size { line: line_number }),
            }
        }
        _ => Ok(None),
    }
}

/// Juge une ligne de données : trois nombres finis.
fn entry(line: &str, line_number: usize) -> Result<(), CubeDefect> {
    let numbers: Vec<Option<f64>> = line
        .split_whitespace()
        .map(|word| word.parse::<f64>().ok().filter(|value| value.is_finite()))
        .collect();
    if numbers.len() != 3 || numbers.iter().any(Option::is_none) {
        return Err(CubeDefect::Entry { line: line_number });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une LUT identité de côté 2, avec son en-tête.
    const IDENTITY: &str = "# un look\nTITLE \"neutre\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\n\
        0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";

    #[test]
    fn a_well_formed_cube_gives_its_side() {
        assert_eq!(check_cube(IDENTITY), Ok(2));
    }

    #[test]
    fn a_cube_without_size_is_refused() {
        assert_eq!(check_cube("0 0 0\n"), Err(CubeDefect::NoSize));
        assert_eq!(check_cube(""), Err(CubeDefect::NoSize));
    }

    #[test]
    fn a_one_dimensional_lut_is_refused() {
        assert_eq!(
            check_cube("LUT_1D_SIZE 2\n0 0 0\n1 1 1\n"),
            Err(CubeDefect::OneDimensional)
        );
    }

    #[test]
    fn a_size_beyond_the_bounds_of_lut3d_is_refused() {
        for text in ["LUT_3D_SIZE 1\n", "LUT_3D_SIZE 257\n", "LUT_3D_SIZE deux\n"] {
            assert_eq!(
                check_cube(text),
                Err(CubeDefect::Size { line: 1 }),
                "{text}"
            );
        }
    }

    #[test]
    fn an_entry_that_is_not_three_finite_numbers_names_its_line() {
        let broken = IDENTITY.replace("1 1 0\n", "1 1\n");
        assert_eq!(check_cube(&broken), Err(CubeDefect::Entry { line: 8 }));
        let infinite = IDENTITY.replace("1 1 0\n", "1 inf 0\n");
        assert_eq!(check_cube(&infinite), Err(CubeDefect::Entry { line: 8 }));
    }

    #[test]
    fn a_missing_entry_is_counted() {
        let short = IDENTITY.replace("1 1 1\n", "");
        assert_eq!(
            check_cube(&short),
            Err(CubeDefect::Count {
                expected: 8,
                found: 7
            })
        );
    }
}
