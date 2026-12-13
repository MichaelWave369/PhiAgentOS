# ΦAgentOS architecture | R0.1

```text
Human operator / trusted host
           |
     AgentKernel Rust library
       |      |         |
 identities  scheduler  capability checks
       |      |         |
    memory  events    checkpoints
```

## Nine planned interfaces

1. Identity: persistent opaque IDs and names.
2. Cognition: model-independent inference interface (future).
3. Memory: locally stored authorized context (in-process proof of concept).
4. Communication: structured inter-agent messages (future).
5. Execution: cooperative turn scheduling (implemented for simulated work).
6. Governance: explicit capability grants by trusted host (not yet an isolation boundary).
7. Experience: typed event records (not yet persistent or cryptographically verified).
8. Adaptation: governed agent updates (future).
9. Continuity: serialized snapshots and interrupted-turn recovery.

## R0.1 invariants

- New agents receive **zero capabilities**.
- A dispatched agent must be Ready and possess ComputeRequest.
- At most `max_running` agents may enter Running through dispatch.
- Stopped agents cannot be re-enqueued.
- Suspended agents must be explicitly re-enqueued.
- Restore never silently claims an interrupted turn was completed.
- Restore discards queue references to missing or ineligible agents and deduplicates entries.

## Threat boundaries

The trusted host controls the library and can call grant/revoke directly. That is not a secure privilege separation. There are no child processes, token isolation, network endpoints, shell hooks, model inference or external repository writes. A malicious host, or a process able to modify the snapshot, can impersonate an administrator or alter state. R0.2 must introduce authenticated administration and validated durable state before tool execution is enabled.
