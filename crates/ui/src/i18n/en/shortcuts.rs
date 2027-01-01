//! English: Zeilen der Kürzelübersicht, je Kürzel und Beschreibung.

use crate::i18n::ShortcutKey;

pub(crate) fn text(key: ShortcutKey) -> (&'static str, &'static str) {
    use ShortcutKey as K;
    match key {
        K::PrDelete => ("Del / Backspace", "Delete selected notes"),
        K::PrQuantize => ("Q", "Quantize selected notes"),
        K::PrQuantizeDialog => (
            "Ctrl+Q / Shift+Q",
            "Quantize dialog: grid, strength, swing, starts or ends (Shift+Q not during step input or the typing keyboard)",
        ),
        K::PrLegato => (
            "Ctrl+L",
            "Legato dialog: extend notes to the next start or set them to the grid length",
        ),
        K::PrVelocityLine => (
            "Alt+drag in the velocity lane",
            "Draw a line: notes under the line take its velocity",
        ),
        K::PrVelocityMenu => (
            "Right click in the velocity lane",
            "Menu: scale velocity, set fixed, crescendo, decrescendo",
        ),
        K::PrDialogKeys => ("Enter / Esc (tool dialog)", "Apply or close the dialog"),
        K::PrSelectAll => ("Ctrl+A", "Select all notes"),
        K::PrCopy => ("Ctrl+C", "Copy selection"),
        K::PrCut => ("Ctrl+X", "Cut selection"),
        K::PrPaste => ("Ctrl+V", "Paste (at the cursor during step input)"),
        K::PrDuplicate => (
            "Ctrl+D",
            "Duplicate the selection right after itself, the clip grows with it",
        ),
        K::PrSplit => (
            "Alt+2 / Alt+3 / Alt+4 / Alt+6 / Alt+8",
            "Split selected notes into equal parts",
        ),
        K::PrSplitMenu => (
            "Right click on a note",
            "Menu: split into 2, 3, 4, 6 or 8 parts",
        ),
        K::PrBand => (
            "Drag on the empty grid",
            "Rubber band: select notes inside the rectangle (Shift adds to the selection)",
        ),
        K::PrShiftClick => (
            "Shift+click on a note",
            "Add the note to the selection or remove it",
        ),
        K::PrKeyClick => (
            "Click on a key",
            "Play the tone through the track's instrument",
        ),
        K::PrKeyDouble => ("Double click on a key", "Select all notes of this pitch"),
        K::PrSemitone => ("Arrow up / Arrow down", "Move the selection by a semitone"),
        K::PrOctave => (
            "Shift+Arrow up / Shift+Arrow down",
            "Move the selection by an octave",
        ),
        K::PrStepMove => (
            "Arrow left / Arrow right",
            "Move the selection by one grid step",
        ),
        K::PrEsc => ("Esc", "Cancel drag"),
        K::PrAltDrag => (
            "Alt while dragging",
            "Move notes and clip length freely, without the grid",
        ),
        K::PrFit => ("F", "Fit the view to the notes"),
        K::PrRuler => (
            "Click in the piano roll ruler",
            "Set the playhead on the grid (Alt for exact)",
        ),
        K::PrGhost => (
            "Ctrl+click on a ghost note",
            "Open the ghost note's clip in the piano roll",
        ),
        K::PrZoom => (
            "Alt+mouse wheel / Ctrl+Shift+mouse wheel",
            "Change row height (zoom vertically)",
        ),
        K::PrStepLower => (
            "Y S X D C V G B H N J M , L . Ö -",
            "Step input: set notes of the lower key row",
        ),
        K::PrStepUpper => (
            "Q 2 W 3 E R 5 T 6 Z 7 U I 9 O 0 P",
            "Step input: set notes of the upper key row (one octave higher)",
        ),
        K::PrStepOctave => ("Arrow up / Arrow down", "Step input: change octave"),
        K::PrStepCursor => (
            "Arrow left / Arrow right / Backspace",
            "Step input: move the cursor",
        ),
        K::PrKeyboard => (
            "Ctrl+K",
            "Typing keyboard on or off (lights up on the keys, records during playback with record armed)",
        ),
        K::PrKeyboardOctave => (
            "Arrow up / Arrow down (typing keyboard)",
            "Typing keyboard: change octave",
        ),
        K::PrKeyboardVelocity => (
            "Page up / Page down (typing keyboard)",
            "Typing keyboard: raise or lower velocity",
        ),
        K::TlDelete => ("Del / Backspace", "Delete selected clips"),
        K::TlSelectAll => ("Ctrl+A", "Select all clips"),
        K::TlCopyCut => ("Ctrl+C / Ctrl+X", "Copy or cut selected clips"),
        K::TlPaste => (
            "Ctrl+V",
            "Paste clips at the playhead (with a track selected from that one on, only onto the same track type)",
        ),
        K::TlDuplicate => (
            "Ctrl+D",
            "Duplicate selected clips right after the selection",
        ),
        K::TlSplit => ("S", "Split the selected clip at the playhead"),
        K::TlMute => ("0", "Mute or unmute selected clips"),
        K::TlEraser => ("E", "Pick the eraser"),
        K::TlRange => (
            "R",
            "Pick the time range tool (Del, Ctrl+C, Ctrl+X, Ctrl+D and S then apply to the range)",
        ),
        K::TlLoopRange => ("Shift+L", "Time range as loop"),
        K::TlLoop => ("L", "Loop on or off"),
        K::TlFollow => ("F", "Follow the playhead on or off"),
        K::TlZoomSelection => ("Z", "Show selected clips"),
        K::TlZoomAll => ("Shift+Z", "Show the whole song"),
        K::TlMarker => ("M", "Set a marker at the playhead"),
        K::TlMarkerPrev => (",", "Jump to the previous marker"),
        K::TlMarkerNext => (".", "Jump to the next marker"),
        K::TlWheel => (
            "Horizontal mouse wheel during playback",
            "Scrolling by hand pauses following until the playhead is back in view",
        ),
        K::TlEsc => (
            "Esc",
            "Cancel a running drag or an open clip menu, otherwise clear the selection",
        ),
        K::TlAltDrag => (
            "Alt while dragging",
            "Move or trim a clip or section freely, without the grid",
        ),
        K::TlCtrlDrop => ("Ctrl when releasing a clip drag", "Copy the clip"),
        K::TlModes => ("1 / 2 / 3 / 4", "Edit mode Grid, Free, Ripple or Position"),
        K::TlSpot => (
            "P",
            "Place the selected clip at a typed position (Position mode)",
        ),
        K::TlSlip => (
            "Ctrl+Alt while dragging inside a clip",
            "Move the content of an audio clip, start and length stay",
        ),
        K::TlGainFine => (
            "Shift while dragging the gain handle",
            "Change clip gain in fine steps",
        ),
        K::TlSectionName => ("Enter", "Accept the section name"),
        K::TrSelect => ("Arrow up / Arrow down", "Select previous or next track"),
        K::TrFirstLast => ("Home / End", "Select first or last track"),
        K::TrMove => (
            "Ctrl+Shift+Arrow up / Ctrl+Shift+Arrow down",
            "Move the selected track up or down",
        ),
        K::TrCollapse => (
            "Arrow left / Arrow right",
            "Collapse or expand the selected track",
        ),
        K::TrMute => ("Shift+M", "Mute the selected track"),
        K::TrSolo => ("Shift+S", "Toggle solo of the selected track"),
        K::TrArm => ("Shift+R", "Arm the selected track for recording"),
        K::TrDuplicate => ("Ctrl+Shift+D", "Duplicate the selected track"),
        K::BeatPaint => ("Drag across steps", "Set or clear steps (one undo step)"),
        K::BeatMenu => (
            "Right click on a track name",
            "Menu: clear, every 2nd step, every 4th step, invert, move",
        ),
        K::BeatCursor => ("Arrow keys", "Move the cursor in the grid"),
        K::BeatToggle => ("Enter / X", "Toggle the step under the cursor"),
        K::BeatRow => ("1 to 9", "Select the cursor's row"),
        K::BrMove => ("Arrow up / Arrow down", "Move the selection"),
        K::BrFold => ("Arrow right / Arrow left", "Open or close a folder"),
        K::BrOpen => ("Enter", "Open the selection"),
        K::BrEsc => ("Esc", "Clear the filter"),
        K::BrType => ("Type text", "Filter the list"),
        K::BrFavorite => ("Right click on a folder", "Add to favorites"),
        K::BrUnfavorite => ("Right click on a favorite", "Remove from favorites"),
        K::HiJump => ("Click on a step", "Jump back or forward to that state"),
        K::HiStep => ("Arrow up / Arrow down", "Undo or redo one step"),
        K::HiEnds => ("Home / End", "Go to the initial state / to the last step"),
        K::InDrag => (
            "Drag an effect",
            "Move to a free slot, swap with an occupied one (track list, mixer, also to other tracks and the master)",
        ),
        K::InCopy => (
            "Shift when releasing",
            "Copy the effect instead of moving it, an occupied slot is replaced",
        ),
        K::InCancel => ("Esc while dragging", "Cancel the drag"),
        K::MxSelect => (
            "Click on a channel strip",
            "Select the track on the Song page",
        ),
        K::MxRename => ("Double click on the name", "Rename the track in place"),
        K::MxMenu => (
            "Right click on a channel strip",
            "Menu with rename, color, mute, solo and reset of fader and pan",
        ),
        K::MxRenameKeys => ("Enter / Esc while renaming", "Accept the name / cancel"),
        K::MxInsertMenu => (
            "Right click on an insert slot",
            "Menu: open, bypass, copy, paste, replace, remove (also in the track list, master row, master column and plugin row)",
        ),
        K::MxFader => ("Double click on fader", "Reset the fader to 0 dB"),
        K::MxPeak => (
            "Click on the peak value",
            "Reset the peak readout and hold lines of the strip",
        ),
        K::MxClipLamp => ("Click on the clip lamp", "Clear the strip's clip indicator"),
        K::MxClipCommand => (
            "Command palette: Reset clip indicators",
            "Clear all clip indicators in the mixer",
        ),
        K::FmClose => (
            "Esc / Tab",
            "Close the full screen mixer, back to the previous page",
        ),
        K::FmSections => (
            "Click on Channels / Inserts / Sends / Routing",
            "Pick the strip sections: all compact, all inserts, all sends, send targets",
        ),
        K::FmStrip => (
            "Click on a channel strip",
            "Select the track (as in the track list)",
        ),
        K::FmRing => (
            "Click on the ring of an insert",
            "Bypass the effect on or off",
        ),
        K::FmInsert => (
            "Click on + at Inserts / right click on an insert",
            "Insert an effect / effect menu",
        ),
        K::FmSend => (
            "Click on + at Sends / right click on a send",
            "Add / remove a send to a send track",
        ),
        K::FmSendWindow => (
            "Click on a send / on its ring",
            "Send window with target, level, pan and PRE/POST / mute the send",
        ),
        K::FmSendWheel => ("Mouse wheel over a send", "Send level in 0.5 dB steps"),
        K::FmInOut => ("Click on In / Out", "Pick input and output of the strip"),
        K::FmMenu => (
            "Right click on a channel strip",
            "Menu with rename, color, track settings, duplicate and delete",
        ),
        K::FmPan => (
            "Drag / mouse wheel / double click on the pan knob",
            "Change pan (Shift for fine) / center it",
        ),
        K::FmFader => (
            "Drag / double click on the fader",
            "Change volume (Shift for fine) / set to 0 dB",
        ),
        K::MoTime => ("Click on the time display", "Switch the time format"),
        K::MoTempo => ("Right click on the tempo", "Popup with Auto BPM"),
        K::MoSignature => (
            "Right click on the time signature",
            "Popup with grid and snap",
        ),
        K::MoTempoWheel => (
            "Mouse wheel on the tempo",
            "Change tempo (Shift for faster)",
        ),
        K::MoMidiClip => ("Double click on a MIDI clip", "Open the piano roll"),
        K::MoClipSelect => (
            "Shift or Ctrl and click on a clip",
            "Add the clip to the selection or remove it",
        ),
        K::MoMarquee => (
            "Drag on empty space",
            "Draw a frame and select all clips inside (Shift to add)",
        ),
        K::MoFrameTool => (
            "Drag with the frame tool",
            "Draw a frame, even starting on a clip",
        ),
        K::MoRangeTool => (
            "Drag with the time range tool",
            "Select a range across tracks (Shift extends), drag the edges to adjust, move inside (Ctrl copies)",
        ),
        K::MoEraser => (
            "Click or drag with the eraser",
            "Delete touched clips, one undo step (Escape while dragging cancels)",
        ),
        K::MoSpot => (
            "Click on a clip in Position mode",
            "Type the start position in bar and beat or as time",
        ),
        K::MoLoopClip => (
            "Drag the top right edge of a clip",
            "Repeat the content (loop), lower on the edge trims as before",
        ),
        K::MoScissors => (
            "Click with the scissors",
            "Split the clip at the mouse, snapped (Alt for free)",
        ),
        K::MoGain => (
            "Drag the gain handle of an audio clip",
            "Change clip gain, with a selection for all selected audio clips",
        ),
        K::MoGainReset => ("Double click on the gain handle", "Reset clip gain to 0 dB"),
        K::MoClipMenu => (
            "Right click on a clip",
            "Menu: rename, cut, copy, paste, duplicate, mute, remove loop, split, join clips, render to new track, delete, color, reset clip gain",
        ),
        K::MoDrop => (
            "Drop an audio file",
            "New track named after the file (an empty audio track is reused)",
        ),
        K::MoAltDrop => (
            "Alt while dropping",
            "Put the clip on the track under the mouse, no new track",
        ),
        K::MoRulerLoop => (
            "Drag in the upper strip of the ruler",
            "Draw the loop range (Alt for free), its edges change the length, the middle moves it",
        ),
        K::MoRulerLoopClear => ("Double click on the loop range", "Delete the loop range"),
        K::MoMarkerClick => ("Click on a marker", "Set the playhead to the marker"),
        K::MoMarkerDrag => (
            "Drag a marker",
            "Move the marker (Alt for free, Esc cancels)",
        ),
        K::MoMarkerRename => ("Double click on a marker", "Rename the marker in place"),
        K::MoMarkerMenu => (
            "Right click on a marker",
            "Menu with rename, delete and loop to the next marker",
        ),
        K::MoTrackHead => ("Double click on a track header", "Open track settings"),
        K::MoEmptyTrack => ("Double click on an empty track", "Create a clip"),
        K::MoSectionNew => ("Double click on the empty section bar", "Create a section"),
        K::MoSectionRename => ("Double click on a section", "Rename the section"),
        K::MoTrackArrow => ("Click on a track's arrow", "Collapse or expand the track"),
        K::MoColumnDrag => (
            "Drag a column border of the track list",
            "Change the width of track, inserts, sends or the whole list",
        ),
        K::MoColumnReset => ("Double click on a column border", "Reset the column width"),
        K::FxDrag => (
            "Drag a knob",
            "Change the value, up is larger, down is smaller",
        ),
        K::FxFine => ("Shift while dragging", "Fine mode, a tenth of the change"),
        K::FxReset => ("Double click on a knob", "Reset the knob to its default"),
        K::FxWheel => (
            "Mouse wheel on a knob",
            "Change the value in steps, Shift for fine",
        ),
        K::FxResetAll => (
            "Reset",
            "Button in the title bar, sets all knobs of the effect to the default",
        ),
        K::FxBandValue => (
            "Click on a value in Multi 4 or Multi 6",
            "Type the value, Enter accepts, Esc cancels",
        ),
        K::FxBandDrag => (
            "Drag in the display of Multi 4 or Multi 6",
            "Set crossover frequency, range or threshold, Shift for fine",
        ),
        K::FxBandTab => (
            "Tab / Shift+Tab in Multi 4 or Multi 6",
            "Select next or previous band",
        ),
        K::FxClose => ("Esc", "Close the effect window"),
    }
}
