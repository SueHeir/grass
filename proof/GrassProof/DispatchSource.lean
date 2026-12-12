import GrassProof.RustDispatch

namespace GrassProof.RustDispatch

/-- The entire module compiled by the Rust scheduler, including its loop and call site. -/
def source := include_str "../../crates/grass_scheduler/src/manager/dispatch.rs"

theorem source_eq : source = render program := by decide +kernel

end GrassProof.RustDispatch
