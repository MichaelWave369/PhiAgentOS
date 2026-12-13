# ΦAgentOS

**Operation First Citizen | R0.1 | Local-first agent operating environment**

An experimental, model-independent **userspace** runtime that treats agents as persistent, governed computational identities. This is not yet a bootable operating system, autonomous worker, model inference server, or secure process sandbox.

## Run

Install stable Rust, then:

```bash
cargo test
cargo run -- demo
```

The demo registers two distinct agents, explicitly grants compute capability, and round-robins four simulated turns. **No external tools, model inference, shell commands or network operations occur.**

## Implemented in R0.1

- Unique agent identities (UUIDv4), names, and lifecycle state machine.
- Default-deny, explicit capability grants and revocations for a small in-process API.
- Deterministic FIFO turn scheduling with running-agent capacity.
- Per-agent string-keyed memory with separate read and write authorization.
- Human-readable JSON snapshot, write-to-unique-temp and rename, with recovery of interrupted running turns into ready state.
- In-process typed event history and unit tests.

## Security and honesty

The kernel is a Rust library invoked by a trusted host process. Its grant/revoke methods are the **administrative API**; there is no authentication or separation between administrators and callers in R0.1. Do **not** expose this library through an untrusted RPC endpoint without implementing authentication, authorization, and isolation. The JSON snapshot contains memory **in plaintext**. The event list is not persistent, signed, immutable, or tamper-evident. Checkpoint durability is best effort and requires additional directory-sync and platform-specific tests. The scheduler is cooperative, not a preemptive CPU/GPU scheduler; it runs simulated turns, not inference.

## Next milestones

- R0.2: explicit trusted administrator boundary, durable append-only records, replay verification and threat model.
- R0.3: guarded subprocess workers, budget caps, timeouts, crash isolation and cancellation.
- R0.4: model adapters with local-first endpoints and manifest-approved network access.
- R0.5: governed inter-agent messages, per-recipient capabilities, provenance, quotas, and human review.
- R0.6: PhiMadaPrime read-only operator UI and authenticated, narrow command surface.
- Later: PhiOS image and heterogeneous WaveLab compute integration, after independent qualification.

## Design principles

**Identity is not model. Model is not authority. Event is not proof. Proposal is not permission. Human oversight outranks autonomous action.**

PHI369 Labs. MIT license.
