# World model v0

Live since MB-018 ([ADR-0012](../adr/0012-world-model-representation.md)). The drafts that were
here moved into `state/`:

| What | File | Schema |
|---|---|---|
| Projects | `state/projects.yaml` | `state/schema/projects.schema.json` |
| Roadmap (milestones, definitions of done) | `state/roadmap.yaml` | `state/schema/roadmap.schema.json` |
| Tasks, one file each | `state/tasks/MB-NNN.yaml` | `state/schema/task.schema.json` |

`minbit validate` checks the references between them (ADR-0012 rule 3).
