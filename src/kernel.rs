use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

pub type AgentId = Uuid;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    MemoryRead,
    MemoryWrite,
    MessagePublish,
    ComputeRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Registered,
    Ready,
    Running,
    Suspended,
    Stopped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub name: String,
    pub state: AgentState,
    pub capabilities: BTreeSet<Capability>,
    pub memory: BTreeMap<String, String>,
    pub turns_executed: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KernelEvent {
    Registered { id: AgentId, name: String },
    StateChanged { id: AgentId, from: AgentState, to: AgentState },
    CapabilityGranted { id: AgentId, capability: Capability },
    CapabilityRevoked { id: AgentId, capability: Capability },
    MemoryWritten { id: AgentId, key: String },
    TurnCompleted { id: AgentId, turns: u64 },
}

#[derive(Clone, Copy, Debug)]
pub struct SchedulerLimits {
    pub max_running: usize,
}

impl Default for SchedulerLimits {
    fn default() -> Self { Self { max_running: 1 } }
}

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("agent not found: {0}")]
    NotFound(AgentId),
    #[error("invalid agent name")]
    InvalidName,
    #[error("invalid transition: {0:?} -> {1:?}")]
    InvalidTransition(AgentState, AgentState),
    #[error("capability denied: {0:?}")]
    Denied(Capability),
    #[error("scheduler capacity reached")]
    Capacity,
    #[error("agent is not running")]
    NotRunning,
    #[error("snapshot contains duplicate agent id")]
    DuplicateId,
    #[error("invalid snapshot version: {0}")]
    SnapshotVersion(u32),
    #[error("snapshot violates scheduler capacity")]
    InvalidSnapshotCapacity,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    agents: Vec<Agent>,
    queue: VecDeque<AgentId>,
}

pub struct AgentKernel {
    agents: BTreeMap<AgentId, Agent>,
    queue: VecDeque<AgentId>,
    events: Vec<KernelEvent>,
    limits: SchedulerLimits,
}

impl AgentKernel {
    pub fn new(limits: SchedulerLimits) -> Self {
        Self { agents: BTreeMap::new(), queue: VecDeque::new(), events: Vec::new(), limits }
    }

    pub fn register(&mut self, name: &str) -> Result<AgentId, KernelError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            return Err(KernelError::InvalidName);
        }
        let id = Uuid::new_v4();
        let agent = Agent {
            id, name: name.into(), state: AgentState::Registered,
            capabilities: BTreeSet::new(), memory: BTreeMap::new(), turns_executed: 0,
        };
        self.agents.insert(id, agent);
        self.events.push(KernelEvent::Registered { id, name: name.into() });
        Ok(id)
    }

    pub fn get(&self, id: AgentId) -> Result<&Agent, KernelError> {
        self.agents.get(&id).ok_or(KernelError::NotFound(id))
    }

    pub fn agents(&self) -> impl Iterator<Item = &Agent> { self.agents.values() }
    pub fn events(&self) -> &[KernelEvent] { &self.events }

    pub fn grant(&mut self, id: AgentId, capability: Capability) -> Result<(), KernelError> {
        let agent = self.agents.get_mut(&id).ok_or(KernelError::NotFound(id))?;
        if agent.capabilities.insert(capability.clone()) {
            self.events.push(KernelEvent::CapabilityGranted { id, capability });
        }
        Ok(())
    }

    pub fn revoke(&mut self, id: AgentId, capability: Capability) -> Result<(), KernelError> {
        let agent = self.agents.get_mut(&id).ok_or(KernelError::NotFound(id))?;
        if agent.capabilities.remove(&capability) {
            self.events.push(KernelEvent::CapabilityRevoked { id, capability });
        }
        Ok(())
    }

    fn require(&self, id: AgentId, capability: Capability) -> Result<(), KernelError> {
        let agent = self.get(id)?;
        if !agent.capabilities.contains(&capability) { return Err(KernelError::Denied(capability)); }
        Ok(())
    }

    pub fn memory_write(&mut self, id: AgentId, key: &str, value: &str) -> Result<(), KernelError> {
        self.require(id, Capability::MemoryWrite)?;
        if self.get(id)?.state == AgentState::Stopped { return Err(KernelError::NotRunning); }
        self.agents.get_mut(&id).expect("checked").memory.insert(key.into(), value.into());
        self.events.push(KernelEvent::MemoryWritten { id, key: key.into() });
        Ok(())
    }

    pub fn memory_read(&self, id: AgentId, key: &str) -> Result<Option<&str>, KernelError> {
        self.require(id, Capability::MemoryRead)?;
        Ok(self.get(id)?.memory.get(key).map(String::as_str))
    }

    fn transition(&mut self, id: AgentId, to: AgentState) -> Result<(), KernelError> {
        let from = self.get(id)?.state;
        let valid = matches!((from, to),
            (AgentState::Registered, AgentState::Ready) |
            (AgentState::Ready, AgentState::Running) |
            (AgentState::Running, AgentState::Ready) |
            (AgentState::Running, AgentState::Suspended) |
            (AgentState::Ready, AgentState::Suspended) |
            (AgentState::Suspended, AgentState::Ready) |
            (AgentState::Registered, AgentState::Stopped) |
            (AgentState::Ready, AgentState::Stopped) |
            (AgentState::Running, AgentState::Stopped) |
            (AgentState::Suspended, AgentState::Stopped)
        );
        if !valid { return Err(KernelError::InvalidTransition(from, to)); }
        if to == AgentState::Running && self.running_count() >= self.limits.max_running {
            return Err(KernelError::Capacity);
        }
        self.agents.get_mut(&id).expect("checked").state = to;
        self.events.push(KernelEvent::StateChanged { id, from, to });
        Ok(())
    }

    pub fn enqueue(&mut self, id: AgentId) -> Result<(), KernelError> {
        let state = self.get(id)?.state;
        match state {
            AgentState::Registered | AgentState::Suspended => self.transition(id, AgentState::Ready)?,
            AgentState::Ready => {},
            _ => return Err(KernelError::InvalidTransition(state, AgentState::Ready)),
        }
        if !self.queue.contains(&id) { self.queue.push_back(id); }
        Ok(())
    }

    pub fn dispatch(&mut self) -> Result<Option<AgentId>, KernelError> {
        if self.running_count() >= self.limits.max_running { return Ok(None); }
        while let Some(id) = self.queue.pop_front() {
            if self.get(id)?.state != AgentState::Ready { continue; }
            self.require(id, Capability::ComputeRequest)?;
            self.transition(id, AgentState::Running)?;
            return Ok(Some(id));
        }
        Ok(None)
    }

    pub fn complete_turn(&mut self, id: AgentId) -> Result<(), KernelError> {
        if self.get(id)?.state != AgentState::Running { return Err(KernelError::NotRunning); }
        let agent = self.agents.get_mut(&id).expect("checked");
        agent.turns_executed = agent.turns_executed.saturating_add(1);
        let turns = agent.turns_executed;
        self.events.push(KernelEvent::TurnCompleted { id, turns });
        self.transition(id, AgentState::Ready)?;
        self.queue.push_back(id);
        Ok(())
    }

    pub fn suspend(&mut self, id: AgentId) -> Result<(), KernelError> {
        self.transition(id, AgentState::Suspended)?;
        self.queue.retain(|candidate| *candidate != id);
        Ok(())
    }

    pub fn stop(&mut self, id: AgentId) -> Result<(), KernelError> {
        self.transition(id, AgentState::Stopped)?;
        self.queue.retain(|candidate| *candidate != id);
        Ok(())
    }

    pub fn running_count(&self) -> usize {
        self.agents.values().filter(|a| a.state == AgentState::Running).count()
    }

    pub fn checkpoint(&self, path: impl AsRef<Path>) -> Result<(), KernelError> {
        let path = path.as_ref();
        let snapshot = Snapshot {
            version: 1, agents: self.agents.values().cloned().collect(), queue: self.queue.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&snapshot)?;
        let tmp = temporary_path(path);
        let outcome = (|| -> Result<(), KernelError> {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, path)?;
            Ok(())
        })();
        if outcome.is_err() { let _ = fs::remove_file(&tmp); }
        outcome
    }

    pub fn restore(path: impl AsRef<Path>, limits: SchedulerLimits) -> Result<Self, KernelError> {
        let file = File::open(path)?;
        let snapshot: Snapshot = serde_json::from_reader(file)?;
        if snapshot.version != 1 { return Err(KernelError::SnapshotVersion(snapshot.version)); }
        let mut agents = BTreeMap::new();
        for agent in snapshot.agents {
            if agents.insert(agent.id, agent).is_some() { return Err(KernelError::DuplicateId); }
        }
        // A crashed running turn is never replayed as though it completed.
        // Resume the agent as Ready, requiring normal scheduler admission.
        for agent in agents.values_mut() {
            if agent.state == AgentState::Running { agent.state = AgentState::Ready; }
        }
        let mut queue = VecDeque::new();
        for id in snapshot.queue {
            if let Some(agent) = agents.get(&id) {
                if agent.state == AgentState::Ready && !queue.contains(&id) { queue.push_back(id); }
            }
        }
        for (id, agent) in &agents {
            if agent.state == AgentState::Ready && !queue.contains(id) { queue.push_back(*id); }
        }
        Ok(Self { agents, queue, events: Vec::new(), limits })
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let suffix = Uuid::new_v4().to_string();
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{suffix}.tmp"));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_by_default_and_revocation() {
        let mut k = AgentKernel::new(SchedulerLimits::default());
        let id = k.register("Worker").unwrap();
        assert!(matches!(k.memory_write(id, "x", "y"), Err(KernelError::Denied(_))));
        k.grant(id, Capability::MemoryWrite).unwrap();
        k.memory_write(id, "x", "y").unwrap();
        k.revoke(id, Capability::MemoryWrite).unwrap();
        assert!(matches!(k.memory_write(id, "x", "z"), Err(KernelError::Denied(_))));
    }

    #[test]
    fn round_robin_capacity_and_restore() {
        let mut k = AgentKernel::new(SchedulerLimits { max_running: 1 });
        let a = k.register("A").unwrap();
        let b = k.register("B").unwrap();
        for id in [a, b] {
            k.grant(id, Capability::ComputeRequest).unwrap();
            k.enqueue(id).unwrap();
        }
        assert_eq!(k.dispatch().unwrap(), Some(a));
        assert_eq!(k.dispatch().unwrap(), None);
        k.complete_turn(a).unwrap();
        assert_eq!(k.dispatch().unwrap(), Some(b));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        k.checkpoint(&path).unwrap();
        let mut restored = AgentKernel::restore(&path, SchedulerLimits::default()).unwrap();
        assert_eq!(restored.get(b).unwrap().state, AgentState::Ready);
        assert_eq!(restored.get(a).unwrap().turns_executed, 1);
        assert_eq!(restored.dispatch().unwrap(), Some(a));
    }

    #[test]
    fn stopped_agent_cannot_resume_or_write() {
        let mut k = AgentKernel::new(SchedulerLimits::default());
        let id = k.register("A").unwrap();
        k.grant(id, Capability::MemoryWrite).unwrap();
        k.stop(id).unwrap();
        assert!(k.enqueue(id).is_err());
        assert!(k.memory_write(id, "x", "y").is_err());
    }

    #[test]
    fn malformed_snapshot_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.json");
        fs::write(&path, r#"{"version":99,"agents":[],"queue":[]}"#).unwrap();
        assert!(matches!(AgentKernel::restore(&path, SchedulerLimits::default()), Err(KernelError::SnapshotVersion(99))));
    }
}
