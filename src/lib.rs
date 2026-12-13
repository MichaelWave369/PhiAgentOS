//! PhiAgentOS: a governed, model-independent agent runtime.
//! R0.1 is a userspace prototype, not a privileged operating-system kernel.
pub mod kernel;

pub use kernel::{Agent, AgentId, AgentKernel, AgentState, Capability, KernelError, KernelEvent, SchedulerLimits};
