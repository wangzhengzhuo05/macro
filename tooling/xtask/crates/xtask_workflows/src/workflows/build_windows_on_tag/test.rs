use super::*;

#[test]
fn windows_workflow_runs_independently_on_github_hosted_runners() {
    let yaml = build_windows()
        .to_string()
        .expect("Windows workflow should serialize");

    assert!(yaml.contains("windows-v[0-9]*"));
    assert!(yaml.contains("${{ inputs.ref || github.ref }}"));
    assert!(yaml.contains("runs-on: ubuntu-latest"));
    assert!(yaml.contains("docker/setup-buildx-action@8d2750c68a42422c14e847fe6c8ac0403b4cbd6f"));
    assert!(!yaml.contains("namespace-profile"));
    assert!(!yaml.contains("nscloud-setup-buildx-action"));
}
