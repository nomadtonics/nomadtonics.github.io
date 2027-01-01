# Database migration — prepared, not yet run

Render free Postgres `nocturne-db` expires **27 Jan 2027**. Popeye's
decision (29 Dec 2026 / 1 Jan 2027): prepare now, migrate later.
Reminder is set for 20 Jan 2027. Nothing here has been run.

## What needs Popeye

A free Neon account/project (his account, his credentials — never
paste the connection string into chat or git).

## Plan (when he says go)

1. Popeye creates a Neon project (Postgres 17, region close to
   Oregon) and copies its connection string.
2. Copy the single state row from the old database to the new one
   **before** switching, from a terminal Popeye controls, with both
   URLs as local shell variables only:

   ```sh
   psql "$OLD_DATABASE_URL" -Atc \
     "SELECT state FROM nocturne_relay_state WHERE id = 1" > /tmp/nocturne-state.json
   psql "$NEW_DATABASE_URL" -c \
     "CREATE TABLE IF NOT EXISTS nocturne_relay_state \
        (id INT PRIMARY KEY, state JSONB NOT NULL, updated_at TIMESTAMPTZ NOT NULL DEFAULT now())"
   # load /tmp/nocturne-state.json as the id=1 row (psql \copy or a
   # parameterised INSERT), then delete the temp file.
   ```

   Skipping the copy loses relay-side bundles, prekeys, queued
   envelopes, invites, encrypted history backups and push
   subscriptions (accounts/contacts on phones survive; people
   re-publish on open, but queued mail and history backups do not).
3. In Render → nocturne → Environment, replace `DATABASE_URL`
   with the Neon string (append `sslmode=require` if Neon does not
   include it; the relay uses TLS for external hosts).
4. Redeploy and verify `/health`: `persistence: "postgres"`,
   `database_write_ok: true`, and `state_counts` matching the
   pre-switch counts.
5. Send a test message both ways and confirm push still arrives.
6. Rollback: restore the old `DATABASE_URL` value in Render and
   redeploy (only valid before the old database expires).
7. After a day of healthy running, delete the expiring Render
   database.
