//! Docker, in a window: `drg-docker` draws and `drg-docker-root`, which runs as root, asks
//! Docker. They talk through a pipe, a line of JSON for each thing.
//!
//! Nobody is in the "docker" group, because whoever is in it is root without a password. So
//! the one that runs as root only knows how to do what is in `ask::Ask`, and ends with the window.
pub mod ask;
pub mod daemon;
pub mod link;
pub mod world;
