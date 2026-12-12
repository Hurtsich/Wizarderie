-- Requests carry their form (plan I2 §6.1, measured N2): no column is rebuilt, the index
-- `requests_open` and the freezes survive.
ALTER TABLE requests ADD COLUMN form TEXT NOT NULL DEFAULT '{}';   -- JSON: the RequestForm
ALTER TABLE requests ADD COLUMN applied_by   TEXT;                 -- who said what was done with the answer
ALTER TABLE requests ADD COLUMN applied_at   INTEGER;
ALTER TABLE requests ADD COLUMN applied_note TEXT;

-- The labels of I1 become options with an id: o1, o2… in their order.
UPDATE requests SET form = json_object(
  'context', '', 'why', '', 'steps', json('[]'), 'criteria', json('[]'), 'fields', json('[]'), 'links', json('[]'),
  'options', json((SELECT json_group_array(json_object(
                 'id', 'o' || (j.key + 1), 'label', j.value, 'implies', '',
                 'pros', json('[]'), 'cons', json('[]'), 'recommended', json('false')))
               FROM json_each(requests.options) AS j)));

-- An answer of I1 named positions; the first one becomes the choice.
UPDATE requests SET answer = json_object(
  'choice', (SELECT 'o' || (j.value + 1) FROM json_each(requests.answer, '$.options') AS j LIMIT 1),
  'values', json('{}'),
  'text', json_extract(answer, '$.text'))
  WHERE answer IS NOT NULL;

-- What was answered before nobody was asked to apply: nothing is owed for it.
UPDATE requests SET applied_by = 'system', applied_at = answered_at WHERE answered_at IS NOT NULL;

ALTER TABLE requests DROP COLUMN options;

ALTER TABLE cards ADD COLUMN gesture_for INTEGER REFERENCES cards(id);   -- the card that asked this gesture
