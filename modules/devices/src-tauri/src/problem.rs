//! What can go wrong. The page says it in words and tells what to do.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// Unplugged, or held by another program.
    Gone,
    Slow,
    /// The list of USB devices could not be read.
    Inventory,
    /// A Logitech receiver is there, but no mouse answers.
    Asleep,
    /// The mouse that answers is not the one we know.
    OtherModel,
    TwoMice,
    TwoBases,
    NoBase,
    /// The answer makes no sense for a device we know. Nothing was written.
    Unexpected,
    /// The device said no.
    Refused,
    /// What was asked is outside what the device accepts.
    Invalid,
    /// The device no longer has the settings the page shows.
    Changed,
    /// The device did not confirm. The values from before are back.
    Restored,
    /// The device did not confirm, and its values could not be put back.
    Partial,
    /// Another program that drives the same devices is running.
    Conflict,
    /// The programs that are running could not be listed.
    Unchecked,
    MemoryUnknown,
    MemoryPartial,
    MemorySame,
    /// The memory wears out: two writes must not follow each other closely.
    TooSoon,
    LowBattery,
    Backup,
    LeftClick,
    LastProfile,
    ActiveProfile,
    Delays,
    NoChannels,
    ChannelRefused,
    IoCenter,
    Name,
    NameTaken,
    TooMany,
    /// The saved profiles could not be read or written.
    Profiles,
    /// The chosen file does not hold a profile.
    BadFile,
}

pub type Result<T> = std::result::Result<T, Problem>;
