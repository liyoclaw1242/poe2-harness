# Pricing reward screens (Ritual favours, Runes of Aldur remnants): feasibility (2026-12-04)

Owner question: can the appraiser show prices for every item on a reward screen (the Ritual favour window, the
Runes of Aldur remnant reward list) instead of one hovered item per hotkey? Read-only study; nothing built.
Sources were read on 2026-12-04; items marked *inferred* are not confirmed by a source or by an in-game test.

## What the screens are
- **Ritual (PoE2).** After the altars of a map, pages of favours (mostly Uniques and Omens; currency on Rite of the
  Nameless maps), each with a Tribute price; buy, defer, or reroll the page (about 1000 Tribute, once per map by
  default). No fixed count per page found. 0.5.5 changed deferring and the Tribute display.
  (maxroll.gg/poe2/resources/ritual, mobalytics.gg/poe-2/guides/ritual, poe2wiki Ritual_Altar snippet,
  ezg.com 0.5.5 article.)
- **Runes of Aldur (0.5.0 league).** Each zone has an Ezomyte Remnant; clicking it opens a recipe screen listing every
  reward the player can pick (mostly the ~100 new socketable Runes, Kalguuran skill gems, Verisium); picking one fills
  its runes and spawns a pack that drops it. A list of options to choose one from. (poe2wiki Runes_of_Aldur,
  poe-vault league guide.)
- Whether each screen shows item **names as text** or only **icons** until hovered: not found; needs an in-game look.

## What GGG allows (pathofexile.com/developer/docs, Third-Party Policy; Terms of Use cover PoE and PoE2)
- Macros: "must be invoked manually by the user", "one set function", "may only perform one action that interacts
  with the game"; automated key presses or other inputs fall under these rules.
- Overlays may use "information sourced from the screen, the clipboard, or the game's logs" if the user knows what is
  done with it, and **"Reading from the screen or clipboard may only be performed once per manual key press."**
- Apps that interact with the game or its files: against the Terms (7b, 7c, 7i), account termination. A community
  guide quotes GGG as not wanting macros to move the mouse cursor (unverified wording). GGG approves no community app.

## Options
| | how | fits the written rules | build cost | notes |
|---|---|---|---|---|
| A. Hover + hotkey per item (today) | the existing Ctrl+C capture, one item per press | yes (one clipboard read per press) | none | works only where the game copies the item; PoE1 exceptions exist (Heist curio, Kirac, div tab). Ritual: *inferred* to work (favours are real items); remnant options: not found |
| B. One press, one screenshot, recognise the screen | capture the game window once per press; OCR names (Windows.Media.Ocr, built into Windows, en and zh-Hant with the language pack) or match icons; price by name from the poe.ninja data the appraiser already has; draw prices beside each entry | yes as written (one screen read per manual press, no input sent to the game) | large: capture, layout detection per screen and resolution/UI scale, OCR or icon matching, overlay positioning | how poe2mt's paid "Ritual Loot Overlay" and free "Rune Rewards Overlay" appear to work (*inferred*: its changelog mentions scanning the screen and OCR; 2-3 s per scan) |
| C. One press, Ctrl+C on every item | move the cursor over each entry and copy | **no**: many clipboard reads and inputs per press, cursor movement | medium | rejected |
| D. Client.txt or an API | read what the game logs | n/a | — | no evidence the game logs reward items; the official API has no reward list. Rejected |

## Details for option B
- **Names vs icons.** If a screen shows names (likely for the remnant recipe list, *inferred*), Windows OCR on that
  region gives text; names map to items through the appraiser's existing name lists (English, and zh-TW through the
  zh data). If a screen shows icons only (possible for Ritual), recognition needs icon matching against item art.
  Item art may not be committed (repository rule); a runtime cache downloaded from the trade/ninja CDN would be a new
  allowed host and needs an owner decision.
- **Prices by name are enough here.** Ritual favours are mostly Uniques and Omens and remnant rewards are Runes,
  gems and currency; poe.ninja prices these by name (no roll-dependent rare items), which the appraiser already
  fetches. Variant uniques (several bases or roll-dependent values) show a range or "varies".
- **Screen capture on Windows.** Windows Graphics Capture or BitBlt of the game window; the game must be in windowed or
  windowed-fullscreen (the overlay already requires that). Resolution and UI-scale changes need a layout detection
  step or a one-time calibration.
- **Privacy.** The screenshot stays in memory, is never saved or sent; the log records only that a scan ran.
- **Risk.** Within the written rule, but GGG states no community app is approved and will not rule on specific
  tools. The same risk class as any OCR overlay (Lailloken UI, PoE-Enchantress, poe2mt).

## Recommendation
1. **Now, no code:** the owner checks in game (a) whether the price hotkey works on a Ritual favour and on a remnant
   reward option, (b) whether each screen shows names or only icons, and takes a screenshot of each screen (kept
   private, not committed). If (a) works, option A already prices them one by one.
2. **If wanted after that:** option B for the remnant list first (text, OCR, no art), as a gated phase: one hotkey,
   one screenshot, prices beside each option, en and zh-TW, Windows OCR (no new dependency). Ritual by OCR only if it
   shows names; if it shows icons, decide first on an icon cache and its host.
3. Option C and memory/log reading are out.

## Questions for the owner
1. Test the hotkey on a Ritual favour and on a remnant reward option; does it price them?
2. Screenshots of both screens (names shown, or icons only)?
3. If the remnant list shows names: build option B for it?
4. For Ritual with icons only: allow a runtime icon cache from the trade/ninja CDN (a new allowed host), or skip it?
