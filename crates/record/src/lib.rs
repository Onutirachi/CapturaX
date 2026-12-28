//! Recording to MP4 (spec 20261126-171330-recording, plan "Recording pipeline"): the encoder
//! table, the bitrate table, file names, the recording pipeline and the feeder that paces
//! screens and windows. No OS calls: handles come in as integers, and anything else goes through
//! `crates/platform` in the app.

mod balance;
pub mod bitrate;
pub mod encoders;
pub mod feeder;
pub mod fit;
pub mod name;
pub mod overload;
pub mod pipeline;
