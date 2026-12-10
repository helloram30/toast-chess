# Running the bots on Lichess

There are two bots, and each needs **its own new Lichess account**:

| Bot | Engine | What it is |
|---|---|---|
| e.g. `ToastEngineBot` | `engine/target/release/toast` | Toast at full strength. Its rating tracks engine progress. |
| e.g. `GummyTwinBot` | `ml/.venv/bin/toast-me` | Your digital twin: your moves where you have history, Toast elsewhere. |

Start with the Toast bot, and add the twin once that one works.

> ⚠️ **Never use your main account.** Upgrading an account to a bot is permanent and only works on an account that has never played a game. A bot account also can't play as a normal human player.

## 1. Build everything

```bash
cd toast-chess/engine && cargo build --release
cd ../ml && source .venv/bin/activate
gummy import && gummy train      # writes ml/model.json, which toast-me loads by default
```

Check both engines in a GUI (Cute Chess, En Croissant) before going online.

## 2. Create the bot account and token

1. Sign out of your main account, or use a private window, and create a new account (e.g. `ToastEngineBot`). Don't play any games on it.
2. Signed in as the bot, create a personal API token with the **bot play** scope. Save it somewhere safe; Lichess shows it only once.
3. Never commit the token. `.gitignore` already excludes `.env`.

## 3. Install lichess-bot

[lichess-bot](https://github.com/lichess-bot-devs/lichess-bot) is the official bridge between UCI engines and Lichess. Clone it *next to* this repo, not inside it:

```bash
cd ~/code   # or wherever toast-chess lives
git clone https://github.com/lichess-bot-devs/lichess-bot.git toast-bot
cd toast-bot
python3 -m venv venv && source venv/bin/activate
pip install -r requirements.txt
cp config.yml.default config.yml
```

Follow its wiki ("Upgrade to a BOT account") to upgrade the new account with your token. This step is irreversible.

## 4. Point it at Toast

In `config.yml`, set the token, then in the `engine` section:

| Setting | Toast bot | Twin bot |
|---|---|---|
| directory | `../toast-chess/engine/target/release` | `../toast-chess/ml/.venv/bin` |
| name | `toast` | `toast-me` |
| protocol | `uci` | `uci` |

Key names change between lichess-bot versions, so match them to the comments in your `config.yml.default` and the "Configure lichess-bot" page in its wiki.

Useful extras:
- **Challenge filters:** to start, accept only standard chess at blitz and rapid. Toast has no opening book or pondering yet, so bullet will hurt.
- **UCI options for the twin** (via the engine options section): `MinCount` (default 2), `Temperature` (1 = your real move frequencies, 0.5 = stick closer to your main lines), `MaxDepth` (cap Toast's search so the twin plays nearer your level; try 3 to 5).

## 5. Run it

```bash
cd toast-bot && source venv/bin/activate
python3 lichess-bot.py     # entry point per lichess-bot's README; check it if this changes
```

Challenge the bot from your main account. On your Mac, `caffeinate -i python3 lichess-bot.py` stops it from sleeping mid-game.

For 24/7 play, run it on an always-on machine (a Raspberry Pi or a small VPS) as a service. Edit the paths and user in [`deploy/toast-bot.service`](../deploy/toast-bot.service), then:

```bash
sudo cp deploy/toast-bot.service /etc/systemd/system/
sudo systemctl enable --now toast-bot
journalctl -u toast-bot -f      # watch the logs
```

## 6. Track progress

```bash
gummy rating ToastEngineBot
```

This shows each time control's starting rating, current rating, peak, and change. After every engine improvement, note the change here and in the PR. That's your proof each feature made Toast stronger.

## Updating the bots

```bash
cd toast-chess && git pull
(cd engine && cargo build --release)
(cd ml && gummy import && gummy train)    # refresh the twin with your newest games
sudo systemctl restart toast-bot           # or restart lichess-bot by hand
```
