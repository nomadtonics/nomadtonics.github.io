# GIF & sticker search in Nocturne (v24)

The sticker/GIF tray can search a real GIF library through a free
third-party API — Tenor (Google) or Giphy. The API key lives only
on the relay as an environment variable; it is never sent to the
browser. GIF previews and the GIF you pick are fetched through the
relay (`/api/gif/media`, provider hosts only, size-capped), and the
chosen GIF is embedded in the end-to-end encrypted message like a
photo — no hotlinking, the provider never sees who you sent it to.

Without a key, the tray shows a graceful not-set-up state —
Create sticker, recents, favourites and Upload GIF still work.

Since v24 the tray is provider-only: the local sticker packs and
built-in GIFs were removed. With a **Giphy** key the sticker tab
shows Giphy Stickers trending by default, with search/chips;
tapping one downloads it through the relay and sends it encrypted
as a sticker. Create sticker, recents, favourites and Upload GIF
(your own) remain. The tray shows the required "Powered by GIPHY"
attribution whenever provider results are on screen. Tenor has no
sticker API, so the sticker tab needs a Giphy key.

## Option A — Tenor (recommended, generous free quota)

1. Go to https://developers.google.com/tenor and sign in with a
   Google account.
2. Open the Google Cloud console link there, create (or pick) a
   project, and enable the **Tenor API**.
3. Under **APIs & Services → Credentials**, create an **API key**.
4. Copy the key.

## Option B — Giphy

1. Go to https://developers.giphy.com and create a free account.
2. **Create an App** → choose **API** (not SDK).
3. Copy the API key it gives you. (Free beta keys are rate-limited;
   that's fine for personal use.)

## Set it on Render

1. Render dashboard → the **nocturne** web service → **Environment**.
2. Add one variable (Tenor wins if both are set):
   - `TENOR_API_KEY` = your Tenor key, **or**
   - `GIPHY_API_KEY` = your Giphy key
3. Save — Render redeploys automatically. No code change needed.

Check it worked: open https://nocturne-hv4p.onrender.com/health —
`"gif_provider"` should say `"tenor"` or `"giphy"` (not `"none"`),
and the tray's GIF tab will show trending GIFs with working search.

## How it works / limits

- Relay endpoints: `GET /api/gif/trending`, `GET /api/gif/search?q=…`,
  `GET /api/sticker/trending`, `GET /api/sticker/search?q=…` (Giphy),
  `GET /api/gif/media?u=…` (media proxy, Tenor/Giphy hosts only).
- Search responses are cached on the relay for 10 minutes
  (64 entries max) to stay inside free quotas and relay memory.
- A GIF must be ≤ 900 KB to send (encrypted-envelope cap); the
  picker picks the smallest suitable rendition and tells you if a
  GIF is too big.
- Content filter: Tenor `medium`, Giphy `pg-13`.
