use phiagentos::{AgentKernel, Capability, SchedulerLimits};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("demo") => {
            let mut kernel = AgentKernel::new(SchedulerLimits::default());
            let architect = kernel.register("PhiArchitect")?;
            let scientist = kernel.register("PhiScientist")?;
            for id in [architect, scientist] {
                kernel.grant(id, Capability::ComputeRequest)?;
                kernel.enqueue(id)?;
            }
            for _ in 0..4 {
                if let Some(id) = kernel.dispatch()? {
                    println!("dispatch: {}", kernel.get(id)?.name);
                    kernel.complete_turn(id)?;
                }
            }
            for agent in kernel.agents() {
                println!("{} {} turns={} state={:?}", agent.name, agent.id, agent.turns_executed, agent.state);
            }
        }
        Some("help") | None => {
            println!("PhiAgentOS R0.1 | Operation First Citizen");
            println!("Usage: phiagentos demo");
            println!("R0.1 simulates governed agent lifecycle and scheduling; no model calls or OS privileges.");
        }
        Some(other) => {
            eprintln!("unknown command: {other}; run phiagentos help");
            std::process::exit(2);
        }
    }
    Ok(())
}
