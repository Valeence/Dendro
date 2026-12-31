//! Everything that can go wrong. The page has a sentence for each.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// The part that reads the sensors is not in this copy of the module, or was changed.
    Missing,
    /// The user or Windows said no to the administrator rights.
    Refused,
    /// The sensors could not be reached, for a reason only Windows knows.
    Start,
    Pawnio,
    /// Another session already reads the sensors.
    Owner,
    /// The link with the helper broke, so the fans are back with the motherboard.
    Closed,
    /// The temperature of the processor is missing or too old.
    Stale,
    /// The temperature of the graphics card is missing.
    Graphics,
    /// A fan under control stopped giving its speed.
    Lost,
    /// A fan does not follow the speed asked.
    Unconfirmed,
    Hot,
    /// Another program sets the fans.
    Conflict,
    /// The motherboard may not have taken every fan back.
    Restore,
    Hardware,
    /// This fan is not turning, or cannot be measured.
    Still,
    /// This output could be the one of a pump.
    Protected,
    /// The curve goes down, or under the lowest speed allowed.
    Curve,
    /// The fans cannot be set on this PC, or not now.
    NoControl,
    /// The settings could not be written.
    Settings,
}

impl Problem {
    /// The word the helper sends before it stops.
    pub fn from_helper(code: &str) -> Self {
        match code {
            "pawnio" => Self::Pawnio,
            "owner" => Self::Owner,
            "stale" => Self::Stale,
            "lost" => Self::Lost,
            "unconfirmed" => Self::Unconfirmed,
            "hot" => Self::Hot,
            "conflict" => Self::Conflict,
            "restore" => Self::Restore,
            _ => Self::Hardware,
        }
    }
}
