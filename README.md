# Agent Canvas

A design workspace where the project includes the artwork, brand guide, and agents that work on it. Start with the Forma Festival example, open a designer or trainer, and point to a specific place on the canvas for feedback.

## Projects

Start in **Projects** on Mac, web or iOS. Recently opened projects follow your opens across devices for cloud work and on the current device for local work. Loading a thumbnail does not move a project into Recents. Use the three-dot menu to rename, duplicate or delete a project. A cloud deletion removes the project and its history for all of your devices.

Choose **New project** to start from scratch or **Import a brand** to build a guide from up to eight logos, reference images and PDFs. Mark alternate logos as variants and add any brand requirements in the brief. The canvas keeps the reference art and a page for new designs. Each PDF becomes a collection of pages and retains its original file. The combined PDF limit is 20 MiB.

**Generate guide** saves the cloud project and sends the selected references, including the PDF pages, to the chosen model. Pip writes an editable design guide and adds the palette to the project. The artwork stays available if the model call fails. On a local project, keep the files on device and run the saved request once a model is connected. A signed-in Mac can also run a local subscription agent.

## Slide decks and multi-page products

Choose **Add product → Slide deck** to start a 1920 × 1080 deck on the current project page. Select a slide to focus it, add blank slides, duplicate one with its notes, or reuse its layers as a fresh layout. Moving artwork on the canvas leaves reading order intact. The navigator changes order and **Arrange** rebuilds the grid with a new row at each section.

**Present** and multi-page PDF output follow that order and omit hidden or skipped frames. Use arrows or Escape on desktop and swipe on iOS. For a whole product PDF, use **Export PDF** on Mac, **Print / PDF** on web, or select the collection in **Overview** and export PDF on iOS. Select an individual frame for a single image.

Carousels use cards, brochures use pages, websites and mobile designs use screens, and new garments start with front and back views. Existing single frames stay intact. Import a PDF through brand setup, the image picker on Mac or web, or **Import PDF** on iOS. New imports support unlocked files up to 20 MB and 128 pages. Each page has a raster reference layer with room for editable overlays. The first image also carries the original PDF for agent review. Reimport older cover-only references to get all pages.

Agents can use `design_product` with ordered `surfaces`, `inspect_canvas` for the frame IDs and `edit_surfaces` to manage the sequence. Use `edit_layers` for frame contents and `preview_artwork` for the overview, a page or the source PDF image. Training trials evaluate one representative frame.

## Mac quick start

Install the current Rust stable toolchain, Xcode command line tools, Bun 1.3.11 and Node 26. The desktop app uses the [Rune UI framework](https://github.com/anomalyco/rune) pinned in `Cargo.toml`.

```sh
bun install --frozen-lockfile
bun run desktop:bundle
open "target/Agent Canvas.app"
```

The development bundle is locally signed for this Mac. It includes the compiled agent helper. For live development use `bun run desktop:dev`. A local canvas can be edited, saved and exported without an account.

- Press **⌘T** to open an agent. The pen and graduation cap in the composer switch between Designer and Trainer. The page or layer next to Send sets the target for the next message. Switching targets preserves the draft.
- The Summary sidebar previews that target and links to your design guide and brand rules. Use the picture-in-picture button to chat over the canvas. The avatar follows the pointer and responds to tool activity. Reduce Motion keeps it still.
- Press **C** and click to leave a comment. New pins default to the agent you last used in the open project. On reopening, the most recent available cloud request sets the default. If there’s no history, the newest agent is selected. You can change the recipient before posting. Replies stay with the original agent. The pin follows the selected artwork as it moves and keeps a page position if its layer is deleted.
- Use **Assets** for logo families, linked variants and reusable artwork. **Checks** shows measurable rules and review items. An intentional exception can be scoped to one instance with **Ignore here** and later restored.
- Try **R**, **O**, **T**, **P**, **F**, **Shift+A** and **Shift+1** for rectangle, ellipse, text, pen, frame, auto layout and fit. **?** shows the shortcut list.
- Open **Apparel** to try the garment surface. The fabric preview follows edits while the print artwork remains flat. Export with **⌘⇧E** to PNG, JPEG, WebP, SVG or a raster PDF.
- Choose **Cloud → Save to Cloud** to upload a local document. New projects default to cloud storage while signed in. You can choose **On this Mac** instead. Save local changes with **⌘S**. Projects managed by the Mac app live under `~/Library/Application Support/Agent Canvas/Projects`.

A clean render can also be made from the command line. Choose an unused output filename.

```sh
target/release/agent-canvas --render demo target/poster.png --layer 20 --scale 1
```

## Web editor

[Open Projects](https://agent-canvas.maxw.app/) to create or import a local project in your browser profile. Browser projects autosave to IndexedDB. Clearing website data removes them, so download a portable `.canvas` copy to keep a separate backup. [Sign in](https://agent-canvas.maxw.app/login) to create cloud projects or upload a local copy. The [public demo](https://agent-canvas.maxw.app/demo) keeps edits in the current tab only.

The browser and desktop share the [Rune canvas editor](RUNE-WEB.md). The browser loads it through WebAssembly and needs WebGPU or WebGL2 for interactive editing. It supports direct selection and resizing, drawing, text, image import, product frames, logo variants, brand rules, agent tabs and pinned feedback. The inspector and layers appear as sheets on smaller screens. Use the title menu for the guide, exports and keyboard shortcuts. On a cloud project, **Version history** restores a revision as a new edit. The Mac app is required to start a subscription model. A browser can record a note for that model and display its synced result.

## iPhone, iPad and iPhone Duo

The native app embeds the shared Rune editor in a Metal-backed UIKit view. SwiftUI owns the controls, project library, chat and adaptive layout. UIKit anchors pinch zoom to the viewport and forwards coalesced Pencil samples to the same Rust gesture code as desktop and web. The offscreen Swift painter supplies raster exports and thumbnails. It targets iOS 26 and later. Use Xcode 27.3 with the Metal compiler for the Duo APIs and the shared portrait shader.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
open apps/ios/AgentCanvas.xcodeproj
```

Select **AgentCanvas**, pick a simulator and run. Xcode builds the Rust library as part of the app. If the Metal toolchain is missing, install it from Xcode Components or run `xcodebuild -downloadComponent MetalToolchain`. Intel simulator builds use the `x86_64-apple-ios` Rust target. For a physical device, choose your development team in Signing & Capabilities.

- Tap **+** in Projects to start from scratch or import a brand from Photos and Files. The account button connects your cloud library. Opening a `.canvas` file from Files keeps a copy on the device. To upload one, choose the folder button and **Import to cloud**. Use the title menu in an open project to return to Projects, save a copy or export. The example and other local files save on this device. **Save to cloud** creates a synced copy. Cloud projects reconnect on activity and keep a private recovery draft while edits are pending.
- Tap to select, drag to move, pinch to zoom and pan, and double-tap to reach nested artwork or edit text. Apple Pencil draws directly in Move mode. Tap Comment and point to a spot to start a thread. Tap the portrait for chat or use the floating window button to keep working on the canvas.
- Controls share one row when space allows. The cover display stacks them. On a partially open Duo, the canvas and inspector or chat occupy opposite sides of the fold. The iPad adds a tab strip, optional sidebars and keyboard shortcuts.
- Export PNG for the visual preview, SVG for flat artwork, or a portable `.canvas` file with images, guide, conversations and editable layers.

## Agents

On Mac, a local rebuild may have a new code identity. The app checks Keychain silently when you open a window. If macOS needs permission, choose **Cloud → Use saved login…** or **Settings → Use saved ChatGPT login…** when you want to reconnect. Dismissing the request leaves local editing available. Offscreen previews and scripted renders start without any accounts.

The chat renders Markdown replies and shows an expandable history of tool calls, including status and counts where available. It saves up to 128 calls per message. Tool arguments, file bytes and private model messages stay out of that history.

The same [AI SDK](https://ai-sdk.dev/) loop in `packages/agent-runner` handles cloud and Mac sessions. Tools operate on editable layers. A trainer can revise the project’s `DESIGN.md`, add a rule, and request a fresh one-shot design. It checks the example and the fresh design separately. A measurable issue must reproduce on the example and pass on the new result to be called verified. After three attempts it keeps the most recent design for review. Qualitative feedback stays available to the next agent. All brand checks are advisory.

When you reference an individual layer or pin a comment, the agent sees a rendered preview. It can request focused crops, individual layers, components, or whole pages with `preview_artwork`. Apparel previews use the flat print artwork. The model receives those images as native AI SDK attachments for the current step. Checkpoints and chat events keep the references. Use `inspect_vector` to read exact anchors and Bézier handles in layer-local pixels and `edit_vector` to make reversible path edits.

- **Cloud models** use Vercel AI Gateway and [Workflow](https://workflow-sdk.dev/). Users of the hosted app do not need their own provider API keys. The deployment uses [Vercel OIDC](https://vercel.com/docs/ai-gateway/authentication-and-byok/oidc) for AI Gateway, and usage is charged to the hosting team. A step checkpoint contains the draft and model/tool state. A finished run commits a change set against the current project. The chat can be reopened after the window closes. Hosted model calls can incur charges.
  Desktop, web, iOS and the runner share [one model catalog](packages/canvas-core/models.json). GPT-6.3 Astra is the default for new agents. Saved choices stay pinned. Rates are in US dollars per million input and output tokens. The provider calculates actual charges. Run `bun run models:check` to compare the catalog with tool-capable Gateway models, check rates and spot new releases.
- **Continue** resumes a paused task with a fresh allowance. A cloud task pauses when its estimated model spend reaches $1 across all steps, including training and trial designs. The runner checks after each model call, so the last call can push the total above $1. A task can also pause for response length, context size or step count. An eligible checkpoint preserves the pending work. Older run-limit replies and copies without a checkpoint pick up from the saved artwork and request. Hosted runs and continuations count toward the limit of 12 starts per user per hour.
- **ChatGPT subscription** is an optional local preview on Mac. Choose **Agent Canvas → Settings… → Continue with ChatGPT** and select an eligible model from the separate group in the agent menu. The native process stores OAuth credentials in Keychain, calls OpenAI directly, and exchanges request and response bodies with the packaged helper over private pipes. The desktop app keeps checkpoints under Application Support. Reopening the same unchanged document with the same account can resume from a saved step. For a linked project, visible chat and artwork still sync to the project service. See [OpenAI’s plan usage documentation](https://developers.openai.com/siwc/token-sharing-open-source) for eligibility and limitations.

## Sync and recovery

`packages/canvas-core` owns the document, editor, geometry, resources, products and linting. `packages/canvas-cloud` implements the portable mutation and validation API in Rust. The server and agent helper use its checked-in WebAssembly build. Rebuild it after changes to either Rust package.

```sh
rustup target add wasm32-unknown-unknown
bun run engine:build
```

The service uses Better Auth and a Neon Postgres database. Each project is private to its owner. Multiple devices belonging to that owner can work on the same project. Cross-account sharing and presence are future work.

- An authenticated project WebSocket carries journal entries, edit receipts, run status and AI SDK chat frames. An editor disconnects after 60 seconds without local input or on leaving the foreground. An active cloud run continues independently. Reconnect requests missed revisions and resumes visible chat.
- The server checks the previous value of changed properties. Independent changes can be combined. Concurrent writes to the same property produce a conflict. The editor can keep a copy instead of overwriting work.
- Project snapshots, chunked image transfers, workflow starts and fallback writes use HTTPS. Mutation IDs deduplicate retries across transports. The database records the latest document and an ordered change journal atomically. Snapshots at creation, every 20 revisions, and on large edits bound the cost of replay.
- Project manifests are fetched on open. Native apps cache verified image chunks and PDF attachments for the signed-in session, with disk budgets of 256 MiB on Mac and 192 MiB on iOS. Browsers use private HTTP caches that vary by the session cookie and authorization header. Thumbnails are keyed by project and revision.
- The compact cloud document limit is 3.8 MB. Image data uses owner-scoped, content-addressed 2 MiB chunks. A restored document is limited to 128 MiB.

## Service setup

Configure `apps/web/.env` locally. Use a dedicated development database and fresh random values. Copy the variable names from `apps/web/.env.schema`. Never commit secrets or copy production credentials into the client.

| Variable | Purpose |
| --- | --- |
| `DATABASE_URL` | A direct Neon Postgres connection suitable for session-level `LISTEN` |
| `BETTER_AUTH_URL` | The exact origin, locally `http://127.0.0.1:4301` |
| `BETTER_AUTH_SECRET` | Private random session key of at least 32 characters |
| `CANVAS_INVITE` | Private registration invite of at least 16 characters |

```sh
bun run db:migrate
bun run dev:web
```

Use the migrations, including the notification triggers. Point a Vercel project at `apps/web` with access to workspace packages outside the root. Supply the production origin and private production variables in the project settings. The native build targets `https://agent-canvas.maxw.app`. A self-hosted fork needs to update its endpoint and use its own credentials. Use a Vercel deployment to test the [WebSocket upgrade](https://vercel.com/docs/functions/websockets). Ordinary local Next.js development uses the HTTP endpoints.

## Verification

```sh
cargo clippy --workspace --all-targets -- -D warnings
bun run test:desktop
bun run test:runner
bun run test:web
bun run check-types
bun run --filter web build
```

`bun run test:cloud` runs against a local server on port 4301. It registers two temporary synthetic accounts and removes those accounts from the configured database. The test database must match the targeted server. Production tests are opt-in with `--production` and require the matching private invite in `.vercel/invite.txt`. `--socket` exercises broadcasts and catch-up. `--desktop` checks the Mac client and idle cutoff. `--cache` measures two Mac opens of a synthetic image and PDF project. `--agent`, `--train` and `--brand` invoke metered models. Add `--pdf` to `--brand` to check the guide against page two of a test document.

Run the iOS test plan with **Product → Test**. It covers canvas gestures, preset rendering, layout at different widths, document edits, chat context, image round trips, linked logos and rule exceptions. The opt-in iOS integration test uses a single temporary account and the deployed API. To run it with the matching database and invite configured, set `CANVAS_SIMULATOR_ID` to an installed simulator UUID and run `cd apps/web && node tests/cloud.mjs --production --ios`. It verifies native sign-in, preview and recency behavior, project actions, live editing, background disconnect, replay and pinned comment delivery.

## Design references

[OpenPencil](https://github.com/open-pencil/open-pencil) is a reference for editor workflows and agent tools. This project has its own scene graph and renderer. The ordered change protocol takes inspiration from [Figma’s multiplayer architecture](https://www.figma.com/blog/how-figmas-multiplayer-technology-works/). The web workspace started with Better-T-Stack.
