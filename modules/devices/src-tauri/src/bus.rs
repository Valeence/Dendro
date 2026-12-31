//! One exchange at a time with a device. The tests replace the USB port with an imitation.

use std::time::Duration;

use crate::problem::Result;

pub trait Bus {
    fn send(&mut self, request: &[u8], timeout: Duration) -> Result<()>;
    /// Sends a request, then reads until the answer that belongs to it.
    fn transact(
        &mut self,
        request: &[u8],
        matches: impl Fn(&[u8]) -> bool,
        timeout: Duration,
    ) -> Result<Vec<u8>>;
}
