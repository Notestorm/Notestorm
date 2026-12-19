// Runs the shared tests (../testdata/shared_tests.rs) against the Zig core,
// through the C header and the Rust glue in src/lib.rs.
use notestorm_core_zig as core;
include!("../../testdata/shared_tests.rs");
