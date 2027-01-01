# Blood and bloodyhell

Window can generate Blood for servers built on [bloodyhell](https://github.com/chunkzero/bloodyhell), from the same
TypeScript as the Kotlin. A project may generate both.

A window becomes a struct of what it shows and an enum of what players can do in it. The game keeps its own state, makes
the struct from it whenever something may have changed, and matches the enum. There are no callbacks: a bloodyhell
game's state has to be plain data to survive a live reload.

> [!WARNING]
>
> This target is new and has not been used by a game yet. See [what is missing](#what-is-missing).

## Configure the plugin

```ts
window({
  blood: { namespace: "ui", output: "../ui" },
});
```

`output` is a package of your game, relative to the pack project, and `namespace` is its name. Every build rewrites the
generated files in it. Write its `package.blood` yourself:

```rust
Package {
    name: "ui",
    caps: [],
    deps: [Dep { name: "mc" }, Dep { name: "mc.data" }, Dep { name: "bloodyhell" }, Dep { name: "window" }],
}
```

## Set up the workspace

Blood takes these packages only from inside your workspace, and part of bloodyhell is generated on your machine. So
check out both repositories in it, for example as submodules, and run `just gen` in bloodyhell once. Use the bloodyhell
commit that Window's [justfile](../justfile) names. Then list the packages:

```rust
Workspace {
    members: [
        "game", "ui", "window/blood/window",
        "bloodyhell/pkg/mc", "bloodyhell/pkg/mc/data", "bloodyhell/pkg/bloodyhell", "bloodyhell/pkg/bloodyhell/kit", "bloodyhell/pkg/bloodyhell/run",
        "bloodyhell/pkg/java", "bloodyhell/pkg/java/wire", "bloodyhell/pkg/bedrock", "bloodyhell/pkg/bedrock/wire", "bloodyhell/pkg/bedrock/net",
    ]
    toolchain: "0.0.25"
}
```

Run `blood pkg lock` once, since bloodyhell's Bedrock package has a dependency of its own.

## Windows

A window named `market` generates `ui.Market`, `ui.MarketAct`, and a case of `ui.Act`, the enum of what players can do
in any window. Keep a `window.Windows` in the game's state, show windows through it, and let it hear every event first:

```rust
pub struct Game {
    windows: window.Windows = window.Windows {}
    coins: u32 = 100
}

impl bloodyhell.Game for Game {
    fn on(mut g: Game, mut s: bloodyhell.Server, e: bloodyhell.Event) -> bloodyhell.Reply {
        match g.windows.hear<ui.Act>(mut s, e) {
            // Not about a window of Window's.
            .Other => g.happened(mut s, e),
            // A click on nothing, for example.
            .Quiet => .Deny,
            .Act { player, act: .Market(act), .. } => {
                match act {
                    .Buy => if g.coins >= 10 { g.coins -= 10 },
                    .Closed => return .Deny,
                }
                g.windows.show(mut s, player, g.market())
                .Deny
            }
        }
    }
}

fn Game.market(g: Game) -> ui.Market {
    ui.Market { coins: mc.Text.of("${g.coins}"), can_buy: g.coins >= 10 }
}
```

`show` opens a window, or updates it if the player has it open already, and then sends only what differs. So call it
whenever something in the window may have changed. A field you forget and an act you don't match are both build errors,
and so is any use of something you renamed in the UI.

- An act is about the window as it was last shown, which may be out of date. Check again what the act needs, as `Buy`
  does above, since an overflow stops the server.
- `Closed` comes when the player closes the window, also with a `close` button. It does not come when the game closes
  the window with `g.windows.close(mut s, player)` or shows another one in its place.
- `Heard.Act` also has the `click`, for example to tell a shift click from others. Keys that drop or swap items press
  nothing.
- `g.windows.is_showing<ui.Market>(s, player)` tells whether to update a window for something that happened elsewhere.
- Players can't move items while a window is open.

What each [handle](AUTHORING.md#handles) generates:

| Handle       | Field                                                             | Act                         |
| ------------ | ----------------------------------------------------------------- | --------------------------- |
| `flag`       | `can_buy: bool`                                                   |                             |
| `toggle`     | `affordable: bool`, `initial` by default                          | `Affordable(bool)`          |
| `value`      | `mode: MarketMode`, an enum                                       |                             |
| `selection`  | `category: MarketCategory`, `initial` by default                  | `Category(MarketCategory)`  |
| `text`       | `title: mc.Text`                                                  |                             |
| `sprite`     | `icon: Option<Sprite>`, or an enum of its own with `only`         |                             |
| `tint`       | `tone: MarketTone`, an enum                                       |                             |
| `fraction`   | `health: f64`                                                     |                             |
| `tooltip`    | `offer: Vec<mc.Text>`, the title and the lines, or nothing        |                             |
| `items`      | `stack: bloodyhell.Stack`                                         |                             |
| `collection` | `goods: Vec<bloodyhell.Stack>`, and `goods_selected: Option<u32>` | `Goods(u32)`, with the cell |
| `action`     |                                                                   | `Buy`                       |
| `link`       | `store: Option<str>`, the http or https URL, or nothing           |                             |
| `input`      | `query: str`, what the field is filled with                       | `Query(str)`                |

- A click on a toggle or a selection does not change anything by itself. The act carries the new value: store it and
  show the window again.
- A handle with a `shape` is a `Vec`, or a `Vec` of rows. An entry that isn't there draws nothing. Its act carries the
  index, counted row by row.
- `Market.fit_title(text, suffix)` shortens text so that it fits the text `title` with `suffix` after it.
- A handle that is a word of Blood, such as `match`, fails the build.

### The player's own slots

While a window draws on any of the player's own 36 slots, all of them really hold what the window shows, as on the JVM.
`Windows` keeps the player's items and puts them back however the window ends: the player or the game closes it,
something else opens, or the player quits. `hear` does so before the game sees `Quit`, so that is a safe place to save
them. A window that doesn't draw there leaves the slots alone.

So the slots are not the player's while such a window is open. Put everything that gives, takes, counts, reads or saves
a player's items in `with_items`, which has their own in place while it runs. It does no harm without a window:

```rust
let fits = g.windows.with_items(mut s, player) { s => s.give(.Player(player), sword, 1) == 1 }
if fits { g.coins -= 10 }
```

- An item given without it, or picked up, isn't lost. It joins the player's items when the window is next shown or
  closes, or drops at their feet if there is no room. But it may briefly replace a button, and `give` counts the
  window's free slots, not the player's.
- Taking and counting without it is wrong: `count` and `trade` find buttons instead of the player's items.
- Save on a timer through it too, since nobody has quit then.
- Other players see a button, or nothing, in the player's hand meanwhile.

### Lists

`window.List` keeps where a player is in a list that shows a part of itself. It is plain data too:

```rust
let list = window.List.pages(18)        // Pages of 18 cells.
let rows = window.List.scrolling(27, 9) // Three rows of nine that scroll by one.

list.next(all.len())
ui.Market { goods: list.visible(all), can_next: list.can_next(all.len()) }
```

`list.at(cell, len)` is the place in the list of the cell in an act. It is `.None` for an empty cell.

### Text input

An `input` in a window on an anvil sends an act for every change of the text. Showing the window again keeps what the
player typed, unless `query` is neither that nor what it was before. To be able to clear the field, keep `query` up to
date with the act. As in the other targets, the title only changes with
[`experimental.anvilUpdates`](AUTHORING.md#native-anvil-search).

### Dialogs

A `<Dialog>` generates the same struct and acts as a window, and `show`, `hear`, `is_showing` and `close` work the same.
It opens in place of a window and the other way round. Clicks in it reach the server in a packet of their own, which the
game passes on with one line:

```rust
impl java.Tap for Game {
    fn incoming(mut g: Game, mut s: bloodyhell.Server, from: java.Player, mut p: java.wire.client.Any) -> bloodyhell.Reply { window.tap(mut g, mut s, from.id(), p) }
}
```

`tap` hands what it finds to the game's own `on` as a `.Message`, from which `hear` makes the act.

- Minecraft doesn't say how a player clicked in a dialog, so `click` is always `.Left`.
- Esc, the footer, and a region that closes the window all leave the dialog, and `Closed` comes once.
- The pack draws the items, and only those with a model from the element's `models`: a stack's `model`, or else its
  item. Any other leaves its cell empty. `Windows.warnings` notes each such model once, and builds other than for
  release print it too.
- A player's own slots aren't in a dialog, so it leaves them alone.
- The whole page is sent again when something in it changed. Large pages that change often cost traffic.

## HUDs

A HUD named `purse` generates `ui.PurseHud` with a `text()`. Send it to where it was made for. For the action bar:

```rust
window.show_action_bar(mut s, [player], [ui.PurseHud { coins: mc.Text.of("100"), goal: 0.2 }.text()])
```

It takes several HUDs, the lowest first, and leaves out players who can't see them. Clients hide the action bar after
three seconds, so send it again before. For a boss bar or a board, set its title to `window.stack(huds)`.

## Bedrock

Window's UIs come with a resource pack for Java. bloodyhell also has players on Bedrock, who can't see them, and how
they should is an open question. Until then `show` returns false for them and does nothing, so that the game can give
them something else, such as a form:

```rust
if !g.windows.show(mut s, player, g.market()) { g.show_form(mut s, player) }
```

`window.can_see(s, player)` tells in advance.

## The example

[`blood/example`](../blood/example/example.blood) is a market with tabs, pages, a toggle, an anvil search, and a HUD,
and a workshop in a dialog. It needs Blood 0.0.25, Java, and a build of the plugin:

```bash
just blood-setup     # check out bloodyhell in blood/bloodyhell and generate its code
just blood-pack      # build the resource pack and the example's generated code
just blood-example   # Java on 127.0.0.1:25610, Bedrock on 25611, the pack on 25612
just test-blood      # lint and test the packages
```

Say `/market` or `/workshop` in the game. CI runs `just test-blood` too.

## What is missing

- [Full-screen windows](AUTHORING.md#full-screen-windows). The build leaves them out and warns about it.
- In tooltips, MiniMessage tags other than colors, decorations, `<reset>`, `<newline>`, and `<lang:key>`. The build
  fails and names the tag. `<lang>` also fails in a region with a [hover](AUTHORING.md#hover), because the server has to
  know how wide the text is.
- Waiting for a pause in the typing before the title of an anvil changes, as the JVM runtime does with
  `experimental.anvilUpdates`. It changes at once, which can lose what the player types meanwhile.
- A way to show Window's UIs to [Bedrock](#bedrock) players.

Everything else follows the same compiled definition as Kotlin, with one difference: in a HUD placed by the shader, text
keeps the color of its slot even if it brings its own.
