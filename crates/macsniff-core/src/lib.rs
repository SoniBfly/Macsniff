pub mod advanced_telemetry;
pub mod battery;
pub mod catalog;
pub mod command;
pub mod hardware;
pub mod internals;
pub mod locks;
pub mod manual;
pub mod memory;
pub mod projection;
pub mod radio;
pub mod serial;
pub mod session;
pub mod session_file;
pub mod smc;
pub mod storage;
pub mod stress;
pub mod telemetry;
pub mod verdict;

pub use hardware::{Comparison, ComparisonStatus, HardwareFacts, HardwareReport};
pub use manual::{ManualStatus, ManualTestReport, PortCheck};
pub use projection::{QuestRow, QuestTone, SessionBundle, SessionProjection, UiHints};
pub use serial::{SerialReport, SerialStatus};
pub use session::{
    CheckStatus, InspectionSession, Screen, SellerPromise, SessionError, SessionMutation,
};
pub use verdict::{NextAction, RowStatus, ScoreBreakdown, Verdict, VerdictKind};
