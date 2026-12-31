//! What Archer Player and the browser panel share: the file manager's
//! operations, the LAN helpers of the pages they serve and the wait a wrong
//! PIN costs. No SDL, no sound, no window: the panel must stay small.
pub mod files;
pub mod lan;
pub mod media;
pub mod random;
pub mod throttle;
pub mod upload;
