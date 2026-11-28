-- Planner-assigned change classification, feeds the `{type}` branch-pattern token.
ALTER TABLE runs ADD COLUMN change_type TEXT NOT NULL DEFAULT 'feature';
