//! Built-in system prompts and per-stage task messages.
//!
//! System prompt resolution for a role (first match wins):
//! 1. run override (`RunOverrides.prompts`)
//! 2. repo file `.jobless-developer/prompts/<role>.md` (base branch content in the workspace)
//! 3. latest repo-scoped stored version
//! 4. latest global stored version
//! 5. built-in default (`prompts/defaults/<role>.md`)
//!
//! The output contract (artifact file names and JSON shapes under `/jobless-developer/run`) is
//! appended by the host to the task message, never to the editable system prompt, so editing a
//! system prompt cannot break the pipeline.
