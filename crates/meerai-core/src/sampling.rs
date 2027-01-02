use serde::{Deserialize, Serialize};

pub const DEFAULT_TEMPERATURE: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffortLevel {
    Low,
    #[default]
    Medium,
    High,
    #[serde(alias = "xhigh")]
    ExtraHigh,
    Max,
}

impl EffortLevel {
    pub const ALL: [Self; 5] = [
        Self::Low,
        Self::Medium,
        Self::High,
        Self::ExtraHigh,
        Self::Max,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "extra high",
            Self::Max => "max",
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "extrahigh",
            Self::Max => "max",
        }
    }

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" | "minimal" => Some(Self::Low),
            "medium" | "mid" => Some(Self::Medium),
            "high" => Some(Self::High),
            "extrahigh" | "extra-high" | "extra_high" | "extra high" | "xhigh" => {
                Some(Self::ExtraHigh)
            }
            "max" | "maximum" => Some(Self::Max),
            _ => None,
        }
    }

    pub fn default_temperature(self) -> f32 {
        match self {
            Self::Low => 0.0,
            Self::Medium => DEFAULT_TEMPERATURE,
            Self::High => 0.5,
            Self::ExtraHigh => 0.7,
            Self::Max => 0.9,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::ExtraHigh,
            Self::ExtraHigh => Self::Max,
            Self::Max => Self::Low,
        }
    }

    pub fn cycle_back(self) -> Self {
        match self {
            Self::Low => Self::Max,
            Self::Medium => Self::Low,
            Self::High => Self::Medium,
            Self::ExtraHigh => Self::High,
            Self::Max => Self::ExtraHigh,
        }
    }

    pub fn clamp_to(self, allowed: &[Self]) -> Self {
        if allowed.is_empty() || allowed.contains(&self) {
            return self;
        }
        allowed
            .iter()
            .copied()
            .filter(|level| *level <= self)
            .max()
            .unwrap_or_else(|| allowed[0])
    }

    pub fn next_in(self, allowed: &[Self]) -> Self {
        let allowed = if allowed.is_empty() {
            &Self::ALL[..]
        } else {
            allowed
        };
        let current = self.clamp_to(allowed);
        match allowed.iter().position(|level| *level == current) {
            Some(index) => allowed[(index + 1) % allowed.len()],
            None => current,
        }
    }

    pub fn previous_in(self, allowed: &[Self]) -> Self {
        let allowed = if allowed.is_empty() {
            &Self::ALL[..]
        } else {
            allowed
        };
        let current = self.clamp_to(allowed);
        match allowed.iter().position(|level| *level == current) {
            Some(index) => allowed[(index + allowed.len() - 1) % allowed.len()],
            None => current,
        }
    }
}
