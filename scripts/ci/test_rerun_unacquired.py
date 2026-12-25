#!/usr/bin/env python3
"""Offline tests for the unacquired-runner re-run decision."""

from __future__ import annotations

import unittest
from pathlib import Path

from rerun_unacquired import MAX_ATTEMPTS, decide

ROOT = Path(__file__).resolve().parents[2]
UNACQUIRED = "The job was not acquired by Runner of type hosted even after multiple attempts"
SUPERSEDED = "Canceling since a higher priority waiting request for ci-refs/heads/main exists"


def run(**changes) -> dict:
    return {
        "id": 1, "run_number": 10, "run_attempt": 1, "conclusion": "failure",
        "head_repository": {"full_name": "o/r"}, **changes,
    }


def job(job_id: int = 1, conclusion: str = "cancelled", **changes) -> dict:
    return {
        "id": job_id, "name": f"job {job_id}", "status": "completed",
        "conclusion": conclusion, "steps": [], "runner_name": "", **changes,
    }


def rerun(jobs: list[dict], message: str = UNACQUIRED, newer=(), **changes) -> bool:
    return decide(run(**changes), jobs, lambda _: [message], list(newer))[0]


class RerunDecision(unittest.TestCase):
    def test_reruns_when_only_unacquired_jobs_failed(self) -> None:
        self.assertTrue(rerun([job(1), job(2, "success"), job(3, "skipped")]))
        self.assertTrue(rerun([job()], conclusion="cancelled"))

    def test_any_job_that_ran_keeps_the_run_red(self) -> None:
        ran = job(2, "failure", steps=[{"name": "test"}], runner_name="runner")
        self.assertFalse(rerun([job(1), ran]))
        self.assertFalse(rerun([job(steps=[{"name": "test"}])]))
        self.assertFalse(rerun([job(runner_name="runner")]))
        self.assertFalse(rerun([job(conclusion="failure")]))

    def test_other_cancellations_are_not_rerun(self) -> None:
        self.assertFalse(rerun([job()], message=SUPERSEDED))
        self.assertFalse(rerun([job()], message="Due to capacity constraints, jobs may queue"))

    def test_attempt_limit(self) -> None:
        self.assertTrue(rerun([job()], run_attempt=MAX_ATTEMPTS - 1))
        self.assertFalse(rerun([job()], run_attempt=MAX_ATTEMPTS))

    def test_newer_run_from_the_same_repository_supersedes(self) -> None:
        newer = run(id=2, run_number=11)
        fork = run(id=3, run_number=12, head_repository={"full_name": "fork/r"})
        self.assertFalse(rerun([job()], newer=[newer]))
        self.assertTrue(rerun([job()], newer=[run(), fork]))

    def test_passing_or_incomplete_runs_are_left_alone(self) -> None:
        self.assertFalse(rerun([job(conclusion="success")]))
        self.assertFalse(rerun([job(status="queued")]))
        self.assertFalse(rerun([job()], conclusion="success"))


class RerunWorkflow(unittest.TestCase):
    def test_watches_validation_workflows_only(self) -> None:
        text = (ROOT / ".github/workflows/rerun-unacquired.yml").read_text(encoding="utf-8")
        self.assertIn('workflows: ["CI", "Build desktop app"]', text)
        self.assertIn("scripts/ci/rerun_unacquired.py", text)
        self.assertNotIn("head_sha", text)


if __name__ == "__main__":
    unittest.main()
