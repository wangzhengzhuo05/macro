//! `Build Windows NSIS` — cross-compiles the Tauri desktop application inside
//! a Linux Docker build. It can be called by [`super::build_desktop_on_tag`] or
//! triggered directly by a `windows-v*` tag for a Windows-only release.

use gh_workflow::{
    Event, Expression, Job, Level, Permissions, Push, Run, Step, Use, Workflow, WorkflowCall,
    WorkflowCallInput,
};

use crate::workflows::{steps, vars};

const WINDOWS_TAG_PATTERN: &str = "windows-v[0-9]*";
const WINDOWS_REF: &str = "${{ inputs.ref || github.ref }}";

/// Build the reusable workflow.
pub fn build_windows() -> Workflow {
    Workflow::new("Build Windows NSIS")
        .on(Event::default()
            .push(Push::default().add_tag(WINDOWS_TAG_PATTERN))
            .workflow_call(WorkflowCall::default().add_input(
                "ref",
                WorkflowCallInput {
                    description: "Git ref to check out and build".into(),
                    required: false,
                    input_type: "string".into(),
                    default: None,
                },
            )))
        .add_job("build-windows", build_windows_job(WINDOWS_REF))
        .add_job(
            "publish-windows",
            publish_windows_job(WINDOWS_REF).add_needs("build-windows"),
        )
}

/// Build the x64 Windows NSIS installer entirely inside Docker.
pub fn build_windows_job(ref_expr: &str) -> Job {
    Job::default()
        .name("Build Windows NSIS")
        .runs_on("ubuntu-latest")
        .add_step(steps::checkout_ref(ref_expr))
        .add_step(setup_buildx())
        .add_step(steps::derive_artifact_metadata(ref_expr))
        .add_step(build_installer())
        .add_step(steps::upload_artifact(
            "macro-windows-${{ steps.metadata.outputs.safe_tag }}",
            xtask_paths::runtime_path!("artifacts/*"),
        ))
}

fn publish_windows_job(ref_expr: &str) -> Job {
    Job::default()
        .name("Upload Windows Release Artifacts")
        .runs_on("ubuntu-latest")
        .permissions(Permissions {
            contents: Some(Level::Write),
            ..Default::default()
        })
        .add_step(steps::derive_artifact_metadata(ref_expr))
        .add_step(steps::download_artifacts(xtask_paths::runtime_path!(
            "release-artifacts"
        )))
        .add_step(
            steps::upload_release_artifacts(xtask_paths::runtime_path!(
                "release-artifacts/*"
            ))
            .if_condition(Expression::new(
                "startsWith(steps.metadata.outputs.tag, 'v') || startsWith(steps.metadata.outputs.tag, 'windows-v')",
            )),
        )
}

fn setup_buildx() -> Step<Use> {
    Step::new("Set up Docker Buildx").uses(
        "docker",
        "setup-buildx-action",
        "8d2750c68a42422c14e847fe6c8ac0403b4cbd6f",
    ) // v3
}

fn build_installer() -> Step<Run> {
    Step::new("Build and validate Windows installer in Docker")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            tooling/scripts/build-windows-desktop.sh artifacts
            (
              cd artifacts
              sha256sum --check macro-windows-SHA256SUMS
              installers=(*-setup.exe)
              if [ "${#installers[@]}" -ne 1 ]; then
                echo "expected exactly one Windows NSIS installer" >&2
                exit 1
              fi
            )
        "#})
        .shell("bash")
        .add_env((
            "WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64",
            vars::WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64,
        ))
        .add_env((
            "WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD",
            vars::WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD,
        ))
}

#[cfg(test)]
mod test;
