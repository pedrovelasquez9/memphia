-- Transient links between a prompt hook and remember. Never store the prompt.
CREATE TABLE capture_turn(
 epoch INTEGER NOT NULL REFERENCES hook_epoch ON DELETE CASCADE,
 turn TEXT NOT NULL, client TEXT NOT NULL,
 ticket TEXT NOT NULL UNIQUE DEFAULT (hex(randomblob(16))),
 expires INTEGER NOT NULL DEFAULT (unixepoch()+300),
 state TEXT NOT NULL CHECK(state IN ('open','closed','blocked')),
 reminded INTEGER NOT NULL DEFAULT 0 CHECK(reminded IN (0,1)),
 PRIMARY KEY(epoch,turn)
) STRICT;
CREATE UNIQUE INDEX one_open_turn ON capture_turn(epoch) WHERE state!='closed';
CREATE INDEX expired_turn ON capture_turn(expires);
CREATE TABLE capture_item(
 ticket TEXT NOT NULL REFERENCES capture_turn(ticket) ON DELETE CASCADE,
 digest TEXT NOT NULL,
 form TEXT NOT NULL CHECK(form IN ('require','forbid','prefer','pattern')),
 -- NULL pending, zero withheld, positive ID acknowledged. Forgetting a rule
 -- must not allow a retry to create it again.
 unit INTEGER CHECK(unit>=0),
 PRIMARY KEY(ticket,digest)
) STRICT;
PRAGMA user_version=10;
