//! No workflow runs the gates: a script does, on each machine. Spec M9-1,
//! AC-13.

use std::fs;

use crate::bundle_app::repository;

#[test]
fn m9_1_ac13_no_workflow_runs_the_gates() {
    let folder = repository().join(".github/workflows");
    let workflows: Vec<_> = fs::read_dir(&folder)
        .expect("the workflows")
        .map(|entry| entry.expect("a workflow").path())
        .collect();
    assert!(!workflows.is_empty(), "no workflow in {folder:?}");
    for path in workflows {
        assert!(!path.ends_with("gates.yml"), "{path:?} is there");
        let text = fs::read_to_string(&path).expect("read a workflow");
        assert!(!text.contains("gates.sh"), "{path:?} has gates.sh");
    }
}
