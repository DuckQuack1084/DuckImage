# Feedback design for Duck Image

Duck Image is meant to feel fast and quiet. Feedback should reassure without
interrupting, explain problems where they happen, and never make the user hunt
for what went wrong. These recommendations are written for the current UI
(`Toast`, `ToastKind`, `DuckApp::show_toast`, the bottom-right toast area, and
the Send feedback dialog).

## 1. Choose the right channel for the message

| Situation | Best channel | Avoid |
| --- | --- | --- |
| Action succeeded and the result is already obvious (zoom changed, image rotated, favorite toggled) | No message — the UI state is the feedback | A toast for every click |
| Action succeeded but the result is off-screen or invisible (path copied, frame copied, feedback copied, file moved to Recycle Bin) | Short toast or inline confirmation | Silent success |
| Recoverable failure caused by a user action (open failed, export failed, rename failed) | Toast tied to the action, or inline error next to the control | Modal alert |
| Form input problem (empty feedback, invalid name) | Inline message under the field | Toast that disappears while the user is still typing |
| Background library scan, thumbnail generation, video load | In-place placeholder / subtle progress indicator | Blocking modal or toast per item |
| Destructive or hard-to-reverse action (move to Recycle Bin, overwrite) | Undo toast after the action, or a confirmation dialog for truly irreversible cases | Silent destructive action |
| App/OS failure the user cannot act on (preferences can't save, display work area unreadable) | Persistent banner or a toast that stays until dismissed | Error that auto-dismisses before it can be read |

Rule of thumb: **one action, at most one message**, and only when the user
would otherwise wonder what happened.

## 2. Toast timing and behaviour

The current implementation uses 4 s for info/success and 8 s for errors, with a
manual dismiss button. That is a good baseline; refine it as follows:

- **Read-time based duration.** Roughly 1 s per 12–15 characters, clamped to
  4–8 s. Keep errors at a minimum of 8 s.
- **Never auto-dismiss errors.** Errors should remain until dismissed or
  replaced by a newer, relevant message. If the error is transient, the action
  should surface it inline instead.
- **Pause on hover/focus.** If the pointer is over the toast (or the dismiss
  button has keyboard focus), pause the expiry timer and restart it on leave.
  This also makes the dismiss button reachable.
- **Replace, don't stack.** Keep a single toast slot (as today). If a new
  message arrives while one is visible, replace it, but avoid a stream of
  near-identical messages by de-duplicating the same message within ~1 s.
- **Don't cover content.** Keep the existing viewer offset above the bottom
  controls. In fullscreen, verify the toast does not collide with playback
  controls or filmstrip.
- **Be accessible.** Severity must not rely on dot colour alone: pair it with
  an icon and text (or a short prefix such as "Couldn't …"). Announce toasts
  through the platform accessibility layer if available, and allow Escape or
  the close button to dismiss.

## 3. Write messages like a helpful person

Good messages answer: **what happened**, **why** (when useful), and **what to
do next**. Keep the existing calm tone; avoid exclamation marks and blame.

| Instead of | Write |
| --- | --- |
| Error | Couldn't open "photo.heic". The file may be damaged or use an unsupported codec. |
| Failed to copy | Nothing was copied — this image is still loading. |
| Invalid input | Add a short message before copying feedback. |
| Done | Path copied to the clipboard. |
| Operation failed | Couldn't save "edited.png" to this folder. Choose another location or check that the disk isn't full. |
| Moved to Recycle Bin | Moved "IMG_2041.jpg" to the Recycle Bin. (Optional: Undo button) |

Additional rules:

- Use the user's file name (in quotes) rather than internal IDs or full paths
  when the file is already visible.
- Strip raw backend errors (FFmpeg stderr, OS error codes) unless the text is
  genuinely useful. The benchmark and logs can keep the verbatim error; the
  toast should translate it.
- Sentence case, no trailing period required for short confirmations, and keep
  one line if possible; allow wrapping for errors.
- Don't celebrate routine actions. "Image rotated" is noise; the rotated image
  is the confirmation.

## 4. Destructive actions and undo

- **Move to Recycle Bin** is already recoverable by the OS, but users still
  value a safety net. Show an Undo toast (or keep confirmation only when
  multiple files are selected) and say the file name. Avoid double-confirming
  something that is already reversible.
- **Overwrite / Save a copy** should warn before replacing an existing file
  and make the destination explicit.
- Inline rename should validate live and keep the edit open on failure rather
  than closing and firing an error toast.

## 5. Progress feedback

- Delay visible progress by ~150–200 ms so instant operations do not flash a
  spinner.
- For large images and FFmpeg-backed formats (AVIF, HEIC, PSD, 48 MP JPEGs),
  show a lightweight loading state in the image area while decoding. Keep the
  chrome responsive so the window can still be moved and closed.
- For gallery scanning and thumbnails, let items appear progressively; show a
  subtle count or status only when work is slow or when the library is empty
  because a folder is still being read.
- For exports and saves, disable the triggering button while running, keep the
  old content visible, and report completion with the destination path.
- Video buffering should be distinct from an error; a stalled frame should not
  turn into an error toast until the decoder actually fails.

## 6. Send feedback dialog

Implemented flow (v0.2): the dialog builds a report locally and hands it to
GitHub Issues in the user's browser. Nothing is sent by the app itself.

- **Open GitHub issue** copies the report to the clipboard and opens
  `https://github.com/DuckQuack1084/DuckImage/issues/new` with a prefilled
  title and body. If the encoded body would make the URL too long, the issue
  opens with only the title and the full report stays on the clipboard to paste.
- **Copy report** is the fallback for users who prefer email, chat, or a manual
  issue. Both actions show a toast that says the report was copied and where to
  go next; neither ever claims the report was already submitted.
- Validation is inline under the text box: an empty message shows
  `"Write a short message first."` without a toast, and the hint clears as soon
  as typing resumes. Copy/Open failures stay in the dialog and keep the draft.
- Diagnostics are opt-in via the checkbox and are labeled explicitly: app
  version (`CARGO_PKG_VERSION`), OS/architecture, Windows build, theme, current
  media format/dimensions/category, and a sanitized last-load error with local
  paths/names replaced. They never include file names, paths, or image contents,
  and the dialog says so next to the checkbox.
- The draft clears only after the clipboard copy succeeds. The fixed 4000
  character limit keeps reports readable inside an issue form.

## 7. Consistency checklist

- Every `show_toast` call has a clear severity: `Success` only for completed
  work, `Error` only when the user's goal failed, `Info` for neutral reminders.
- No toast for state that is already visible on screen.
- Errors survive at least 8 seconds and are dismissible; success/info tones
  follow the 4 s baseline.
- Message text is sentence case, names the file or action, and suggests a
  next step when possible.
- Focus remains in the dialog after a validation message; toasts don't steal
  focus.
- Works in light and dark themes with sufficient contrast, and severity is
  conveyed by more than colour.

## 8. Suggested implementation order

1. Add `action` / `sticky` / `created_at` fields to `Toast` and pause-on-hover
   timing in `DuckApp::draw_toast`.
2. ~~Add an inline hint under the feedback text box and a clearer success toast
   in `copy_feedback_to_clipboard`.~~ Done in v0.2 along with the GitHub issue
   flow.
3. De-duplicate identical messages in `show_toast` and make errors sticky.
4. Add an Undo action to the Recycle Bin flow if the shell supports restoring
   the last deleted file.
5. Review each `show_toast` call site and apply the message rules above;
   translate raw FFmpeg/OS errors at the boundary.
