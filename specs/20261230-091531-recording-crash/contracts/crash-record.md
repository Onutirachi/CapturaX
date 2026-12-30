# Contract: The Record of a Crash in the Checks

What a failed Windows run of `ci.yml` leaves when a test's process crashes (FR-010 to FR-012).

## Before the tests

- Only on Windows and only in the `build-test` task. Sets `LocalDumps`: `DumpFolder` a new folder under the runner's temporary
  folder, `DumpType` 1 (mini), `DumpCount` 10.
- On Windows, the test step first takes `SEM_NOGPFAULTERRORBOX` (2) out of the error mode it inherits, without which Windows keeps
  nothing (research R2). Its command stays the same, with no second try.

## After a failed test step

| Case | Result |
|---|---|
| no dump in the folder | nothing is uploaded, no warning |
| one or more dumps | one artifact, `crash-<task>-<os>-<try>` |

The artifact holds each `.dmp`, and for each program that crashed its `.exe` and `.pdb`. It is kept 14 days. The step also writes the
names of the dumps in the log, so that whoever reads the failure knows the artifact exists.

A failure of these steps never makes a red run green, and never hides the test's own error.

## What it never holds

The environment of the process, the full memory, or any file besides those above.

## Reading it

With WinDbg's `cdb`: `.ecxr; kn` gives the place of the crash, `~*kn` every thread. The symbols of GStreamer come from its
installer of the same version with `/TYPE=debug`. The commands are written in the README.
