//! Executor-side services several features share (plan "Design decisions" 3 and 7, research R1):
//! they keep their own design and are lent to the executors through [`crate::features::Shared`].

pub mod apps;
pub mod audio;
pub mod cast;
pub mod pipelines;
pub mod screens;
pub mod sources;
