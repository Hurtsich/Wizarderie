# `MoveFacts` carries the author's harness

The plan's `MoveFacts` has no `author_harness`, so a delegated validation could not judge an approval against
the `review.cross_harness` rule in force: approved by the author's own harness under `prefer`, then validated
by the lead after the user set `require`. The field is added (`Option<String>`, the harness of the card's last
work run); C6, the store,
fills it, as it fills `CardFacts.author_harness`.
