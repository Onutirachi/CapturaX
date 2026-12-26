//! The pipelines that run, the recording's and the live's (code structure T038): each built,
//! stopped and dropped by its own feature's executor, and fed by the sources' executors (the device
//! source's tap, the screen source's sink, the audio inputs' taps), which reach its video and audio
//! inputs here once the feature tells `Note::PipelineBuilt`. Its handles stay on the executors'
//! side: the logic only names the consumer.

use crate::panels::running::Running;
use crate::services::screens::Consumer;

/// The recording's and the live's pipeline, while it runs.
#[derive(Default)]
pub struct Pipelines {
    recording: Option<Running>,
    live: Option<Running>,
}

impl std::fmt::Debug for Pipelines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pipelines")
            .field("recording", &self.recording.as_ref().map(Running::serial))
            .field("live", &self.live.as_ref().map(Running::serial))
            .finish()
    }
}

impl Pipelines {
    /// `consumer`'s pipeline that runs.
    pub fn get(&self, consumer: Consumer) -> Option<&Running> {
        match consumer {
            Consumer::Recording => self.recording.as_ref(),
            Consumer::Live => self.live.as_ref(),
        }
    }

    /// `consumer`'s pipeline that runs, to change (the stats line's clock, the taps' ratios).
    pub fn get_mut(&mut self, consumer: Consumer) -> Option<&mut Running> {
        self.slot(consumer).as_mut()
    }

    /// `consumer`'s place: only its own feature's executor puts a pipeline in or takes it out.
    pub fn slot(&mut self, consumer: Consumer) -> &mut Option<Running> {
        match consumer {
            Consumer::Recording => &mut self.recording,
            Consumer::Live => &mut self.live,
        }
    }

    /// Whether the event of pipeline `serial` is `consumer`'s current one's.
    pub fn current(&self, consumer: Consumer, serial: u64) -> bool {
        self.get(consumer).is_some_and(|running| running.serial() == serial)
    }
}
