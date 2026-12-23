//! Plain data for the plan card: the plan the agent proposed in plan mode, and the user's answer.

/// Where a plan card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanStatus {
    /// Waiting for the user. Its buttons take answers.
    Waiting,
    /// The user approved the plan. The mode is now `ask`.
    Approved,
    /// The user chose to keep planning. The mode stays `plan`.
    KeptPlanning,
    /// The turn or the mode ended before the user answered.
    Expired,
}

impl PlanStatus {
    /// True while the card still takes answers.
    pub fn is_open(self) -> bool {
        self == Self::Waiting
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting for your decision",
            Self::Approved => "Approved",
            Self::KeptPlanning => "Still planning",
            Self::Expired => "No longer open",
        }
    }
}

/// A plan card in the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRequest {
    pub id: String,
    /// The plan text. It is shown as plain text, never as markup.
    pub text: String,
    pub status: PlanStatus,
}

/// What the user chose on a plan card. The id is the card's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanCardEvent {
    Approve { id: String },
    KeepPlanning { id: String },
}
