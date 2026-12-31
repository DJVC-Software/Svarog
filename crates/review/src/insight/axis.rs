//! Les axes d'étiquetage d'un post et les sources d'une étiquette
//! (SV-438).

/// Ce qu'une étiquette nomme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Axis {
    Hook,
    Format,
    Tone,
    Cta,
    Structure,
    Topic,
}

impl Axis {
    pub(crate) const ALL: [Self; 6] = [
        Self::Hook,
        Self::Format,
        Self::Tone,
        Self::Cta,
        Self::Structure,
        Self::Topic,
    ];

    /// Le nom de l'axe, tel que l'écran et le rapport le disent.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Hook => "Accroche",
            Self::Format => "Format",
            Self::Tone => "Ton",
            Self::Cta => "Appel à l'action",
            Self::Structure => "Structure",
            Self::Topic => "Sujet",
        }
    }

    /// Le nom du champ dans le fichier d'étiquettes de l'agent.
    pub(crate) const fn field(self) -> &'static str {
        match self {
            Self::Hook => "hook",
            Self::Format => "format",
            Self::Tone => "tone",
            Self::Cta => "cta",
            Self::Structure => "structure",
            Self::Topic => "topic",
        }
    }
}

/// D'où vient une étiquette, de la plus sûre à la moins sûre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source {
    Hand,
    Agent,
    Guess,
}

impl Source {
    /// Ce que l'écran dit de l'origine.
    pub(crate) const fn said(self) -> &'static str {
        match self {
            Self::Hand => "à la main",
            Self::Agent => "par l'agent",
            Self::Guess => "devinée",
        }
    }
}
