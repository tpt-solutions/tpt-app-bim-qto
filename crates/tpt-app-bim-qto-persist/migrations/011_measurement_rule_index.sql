-- 011: the rule a measurement used (ADR 0021). NULL when no rule matched and the engine's
-- default waste applied. The value is the position in the rule set's `rules` array, not the
-- rule's text: the stored rule set stays the single record of what a rule says.
ALTER TABLE measurements ADD COLUMN rule_index INTEGER;
