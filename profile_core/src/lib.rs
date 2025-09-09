pub mod retroarch;
pub mod roms;
pub mod profiles;
pub mod steam;
pub mod config;

pub fn debug_print_instances() {
    for inst in crate::retroarch::detect_instances() {
        println!("Found {:?} at {}", inst.kind, inst.base.display());
        println!("  saves:  {}", inst.saves.display());
        println!("  states: {}", inst.states.display());
    }
}
