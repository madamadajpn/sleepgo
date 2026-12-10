# FEATURES — SleepGo vs GoLand

Generated from GoLand 2025.x as installed in `~/Applications/GoLand.app` (data only: keymaps `$default.xml` +
`Mac OS X 10.5+.xml`, action descriptors `*.xml`, `ActionsBundle.properties` and plugin bundles, extracted with the
REA tools / `unzip`; no class files were decompiled). Statuses come from reading SleepGo's code (`src/`), and
shortcuts are checked automatically against `src/commands.rs`.

Legend: ✅ done · 🟡 partial (what is missing is noted) · ❌ missing · n/a not relevant to a Go IDE on macOS.
"Source" tells whether GoLand's implementation lives in **JetBrains/intellij-community** (Apache 2.0, class name given)
or in a **proprietary** JetBrains plugin.

## Summary (macOS keymap actions)

| Area | ✅ | 🟡 | ❌ | n/a |
|---|---|---|---|---|
| Editor | 56 | 19 | 55 | 16 |
| Code assistance | 7 | 4 | 7 | 1 |
| Navigation | 47 | 6 | 24 | 2 |
| Search | 12 | 2 | 19 | 0 |
| Refactor | 1 | 3 | 10 | 0 |
| VCS / Git | 2 | 3 | 29 | 0 |
| Run / Debug | 11 | 3 | 18 | 2 |
| Terminal | 1 | 1 | 0 | 0 |
| Tool Windows & Window | 19 | 4 | 12 | 1 |
| Project Tree & Files | 1 | 4 | 8 | 0 |
| Settings | 1 | 2 | 1 | 0 |
| **Total** | **158** | **51** | **183** | **22** |

## Editor

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Copy (`$Copy`) | ⌘C / ⌘Insert | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CopyAction` |
| Cut (`$Cut`) | ⌘X / ⇧⌦ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CutAction` |
| Delete (`$Delete`) | ⌦ / ⌫ / ⌘⌫ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.DeleteAction` |
| Paste (`$Paste`) | ⌘V / ⇧Insert | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.PasteAction` |
| Redo (`$Redo`) | ⌘⇧Z / ⌥⇧⌫ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.RedoAction` |
| Select All (`$SelectAll`) | ⌘A | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SelectAllAction` |
| Undo (`$Undo`) | ⌘Z | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.UndoAction` |
| Auto-Indent Lines (`AutoIndentLines`) | ⌃⌥I | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.AutoIndentLinesAction` |
| Jump Outside Current Bracket/Quote (`BraceOrQuoteOut`) | Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.BraceOrQuoteOutAction` |
| Second Basic Completion (`ClassNameCompletion`) | ⌃⌥Space | ❌ |  | gopls completion only | intellij-community (Apache 2.0): `com.intellij.codeInsight.completion.actions.ClassNameCompletionAction` |
| Close Got It Tooltip (`CloseGotItTooltip`) | Esc | ❌ |  | no Got It tooltips / floating code toolbar | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Basic (`CodeCompletion`) | ⌃Space | ✅ | editor.rs ⌃Space → gopls completion |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.completion.actions.CodeCompletionAction` |
| Go to Next Toolbar Menu (`CodeFloatingToolbar.GotoNextMenu`) | Tab | ❌ |  | no Got It tooltips / floating code toolbar | intellij-community (Apache 2.0): `com.intellij.ui.codeFloatingToolbar.GotoNextFloatingToolbarMenu` |
| Go to Previous Toolbar Menu (`CodeFloatingToolbar.GotoPrevMenu`) | ⇧Tab | ❌ |  | no Got It tooltips / floating code toolbar | intellij-community (Apache 2.0): `com.intellij.ui.codeFloatingToolbar.GotoPreviousFloatingToolbarMenu` |
| Collapse All (`CollapseAll`) | ⌘NumPad- / ⌘- | 🟡 | Command::CollapseAll/ExpandAll | shortcut differs from GoLand | intellij-community (Apache 2.0): `com.intellij.ide.actions.CollapseAllAction` |
| Collapse All (`CollapseAllRegions`) | ⌘⇧NumPad- / ⌘⇧- | ✅ | Command::CollapseAll/ExpandAll |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.CollapseAllRegionsAction` |
| Fold Code Block (`CollapseBlock`) | ⌘⇧. | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.CollapseBlockAction` |
| Collapse Component (`CollapseExpandableComponent`) | ⇧↩ / ⌘NumPad- / ⌘- | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ExpandableActions$Collapse` |
| Collapse (`CollapseRegion`) | ⌘NumPad- / ⌘- | ✅ | Command::CollapseRegion/ExpandRegion |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.CollapseRegionAction` |
| Collapse Recursively (`CollapseRegionRecursively`) | ⌘⌥NumPad- / ⌘⌥- | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.CollapseRegionRecursivelyAction` |
| Fold Selection / Remove Region (`CollapseSelection`) | ⌘. | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.CollapseSelectionAction` |
| Comment with Block Comment (`CommentByBlockComment`) | ⌘⌥/ / ⌘⌥÷ / ⌃⇧/ / ⌃⇧÷ / ⌘⇧/ / ⌘⇧÷ / ⌘⇧÷ | 🟡 | editor.rs toggle_block_comment (⌥⌘/) | needs a selection; ⌃⇧/ and ⇧⌘/ variants not mapped | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.CommentByBlockCommentAction` |
| Comment with Line Comment (`CommentByLineComment`) | ⌘/ / ⌘÷ | ✅ | Command::CommentLine |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.CommentByLineCommentAction` |
| Execute Current Statement in Console (`Console.Execute`) | ↩ | n/a |  | IDE consoles (Java/scripting) | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Execute Current Statement in Multiline Console (`Console.Execute.Multiline`) | ⌘↩ | n/a |  | IDE consoles (Java/scripting) | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Browse Query History (`Console.History.Browse`) | ⌘⌥E | n/a |  | IDE consoles (Java/scripting) | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Open Console (`Console.Open`) | ⌘⇧F10 | n/a |  | IDE consoles (Java/scripting) | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Dump Lookup Element Weights to Log (`DumpLookupElementWeights`) | ⌘⌥⇧W | n/a |  | internal debug action | intellij-community (Apache 2.0): `com.intellij.internal.DumpLookupElementWeights` |
| DuplicatesForm.SendToLeft (`DuplicatesForm.SendToLeft`) | ⌘1 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0): `com.intellij.dupLocator.resultUI.DuplicatesForm$SendToLeftAction` |
| DuplicatesForm.SendToRight (`DuplicatesForm.SendToRight`) | ⌘2 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0): `com.intellij.dupLocator.resultUI.DuplicatesForm$SendToRightAction` |
| Add Carets to Ends of Selected Lines (`EditorAddCaretPerSelectedLine`) | ⇧⌥G | ❌ |  | multi-caret exists (⌃G, ⌥⇧click) but not per selected line | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.AddCaretPerSelectedLineAction` |
| Backspace (`EditorBackSpace`) | ⌫ / ⇧⌫ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.BackspaceAction` |
| Choose Lookup Item (`EditorChooseLookupItem`) | ↩ | ✅ | completion popup (Enter/Tab) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.lookup.impl.actions.ChooseItemAction$FocusedOnly` |
| Choose Lookup Item and Insert Dot (`EditorChooseLookupItemDot`) | ⌃. | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.lookup.impl.actions.ChooseItemAction$ChooseWithDot` |
| Choose Lookup Item Replace (`EditorChooseLookupItemReplace`) | Tab | ✅ | completion popup (Enter/Tab) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.lookup.impl.actions.ChooseItemAction$Replacing` |
| Move Caret to Code Block End (`EditorCodeBlockEnd`) | ⌘⌥] | ✅ | Command::CodeBlockStart/End |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.CodeBlockEndAction` |
| Move Caret to Code Block End with Selection (`EditorCodeBlockEndWithSelection`) | ⌘⌥⇧] | ❌ |  | no selection variant | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.CodeBlockEndWithSelectionAction` |
| Move Caret to Code Block Start (`EditorCodeBlockStart`) | ⌘⌥[ | ✅ | Command::CodeBlockStart/End |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.CodeBlockStartAction` |
| Move Caret to Code Block Start with Selection (`EditorCodeBlockStartWithSelection`) | ⌘⌥⇧[ | ❌ |  | no selection variant | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.CodeBlockStartWithSelectionAction` |
| Complete Current Statement (`EditorCompleteStatement`) | ⌘⇧↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.smartEnter.SmartEnterAction` |
| Context Info (`EditorContextInfo`) | ⌃⇧Q | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.ShowContainerInfoAction` |
| Cut up to Line End (`EditorCutLineEnd`) | ⌃K | ✅ | editor.rs (⌃K) |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.CutLineEndAction` |
| Decrease Font Size in All Editors (`EditorDecreaseFontSizeGlobal`) | ⌃⇧, | ✅ | Command::DecreaseFontSize |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ChangeEditorFontSizeAction$DecreaseEditorFontSizeGlobal` |
| Delete (`EditorDelete`) | ⌦ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.DeleteAction` |
| Delete Line (`EditorDeleteLine`) | ⌘⌫ | ✅ | Command::DeleteLine |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.DeleteLineAction` |
| Delete to Word End (`EditorDeleteToWordEnd`) | ⌥⌦ | 🟡 | TextEdit word delete | relies on egui behaviour, not verified for ⌥⌦ | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.DeleteToWordEndAction` |
| Delete to Word Start (`EditorDeleteToWordStart`) | ⌥⌫ | 🟡 | TextEdit word delete | relies on egui behaviour, not verified for ⌥⌦ | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.DeleteToWordStartAction` |
| Down (`EditorDown`) | ↓ / ⌃N | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretDownAction` |
| Down with Selection (`EditorDownWithSelection`) | ⇧↓ | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretDownWithSelectionAction` |
| Duplicate Line or Selection (`EditorDuplicate`) | ⌘D | ✅ | Command::DuplicateLine |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.DuplicateAction` |
| Enter (`EditorEnter`) | ↩ | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.EnterAction` |
| Escape (`EditorEscape`) | Esc | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.EscapeAction` |
| Focus Gutter (Accessibility) (`EditorFocusGutter`) | ⌥⇧6, F | ❌ |  | accessibility | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.FocusGutterAction` |
| Increase Font Size in All Editors (`EditorIncreaseFontSizeGlobal`) | ⌃⇧. | ✅ | Command::IncreaseFontSize |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ChangeEditorFontSizeAction$IncreaseEditorFontSizeGlobal` |
| Indent Selection (`EditorIndentSelection`) | Tab | 🟡 | editor Tab handling | ⇧Tab unindent not verified | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.LangIndentSelectionAction` |
| Join Lines (`EditorJoinLines`) | ⌃⇧J | ✅ | editor.rs join_lines (⌃⇧J) |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.JoinLinesAction` |
| Left (`EditorLeft`) | ← / ⌃B | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretLeftAction` |
| Left with Selection (`EditorLeftWithSelection`) | ⇧← | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretLeftWithSelectionAction` |
| Move Caret to Line End (`EditorLineEnd`) | ⌘→ / ⌃E / End | ✅ | ⌘←/⌘→ TextEdit, ⌃A/⌃E editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.LineEndAction` |
| Move Caret to Line End with Selection (`EditorLineEndWithSelection`) | ⌘⇧→ / ⇧End | ✅ | ⌘←/⌘→ TextEdit, ⌃A/⌃E editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.LineEndWithSelectionAction` |
| Move Caret to Line Start (`EditorLineStart`) | ⌘← / ⌃A / Home | ✅ | ⌘←/⌘→ TextEdit, ⌃A/⌃E editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.LineStartAction` |
| Move Caret to Line Start with Selection (`EditorLineStartWithSelection`) | ⌘⇧← / ⇧Home | ✅ | ⌘←/⌘→ TextEdit, ⌃A/⌃E editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.LineStartWithSelectionAction` |
| Move Caret to Matching Brace (`EditorMatchBrace`) | ⌃M | ✅ | editor.rs matching_brace (⌃M) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.MatchBraceAction` |
| Move Caret to Page Bottom (`EditorMoveToPageBottom`) | ⌘PgDn | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageBottomAction` |
| Move Caret to Page Bottom with Selection (`EditorMoveToPageBottomWithSelection`) | ⌘⇧PgDn | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageBottomWithSelectionAction` |
| Move Caret to Page Top (`EditorMoveToPageTop`) | ⌘PgUp | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageTopAction` |
| Move Caret to Page Top with Selection (`EditorMoveToPageTopWithSelection`) | ⌘⇧PgUp | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageTopWithSelectionAction` |
| Move Caret to Next Word (`EditorNextWord`) | ⌥→ / ⌃⌥F | 🟡 | TextEdit ⌥←/⌥→ | ⌃⌥F/⌃⌥B variants not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.NextWordAction` |
| Move Caret to Next Word with Selection (`EditorNextWordWithSelection`) | ⌥⇧→ / ⌃⌥⇧F | 🟡 | TextEdit ⌥←/⌥→ | ⌃⌥F/⌃⌥B variants not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.NextWordWithSelectionAction` |
| Page Down (`EditorPageDown`) | PgDn | ✅ | TextEdit |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageDownAction` |
| Page Down with Selection (`EditorPageDownWithSelection`) | ⇧PgDn | ✅ | TextEdit |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageDownWithSelectionAction` |
| Page Up (`EditorPageUp`) | PgUp | ✅ | TextEdit |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageUpAction` |
| Page Up with Selection (`EditorPageUpWithSelection`) | ⇧PgUp | ✅ | TextEdit |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PageUpWithSelectionAction` |
| Paste as Plain Text (`EditorPasteSimple`) | ⌘⌥⇧V | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.SimplePasteAction` |
| Move Caret to Previous Word (`EditorPreviousWord`) | ⌥← / ⌃⌥B | 🟡 | TextEdit ⌥←/⌥→ | ⌃⌥F/⌃⌥B variants not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PreviousWordAction` |
| Move Caret to Previous Word with Selection (`EditorPreviousWordWithSelection`) | ⌥⇧← / ⌃⌥⇧B | 🟡 | TextEdit ⌥←/⌥→ | ⌃⌥F/⌃⌥B variants not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PreviousWordWithSelectionAction` |
| Right (`EditorRight`) | → / ⌃F | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretRightAction` |
| Right with Selection (`EditorRightWithSelection`) | ⇧→ | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretRightWithSelectionAction` |
| Scroll to Center (`EditorScrollToCenter`) | ⌃L | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ScrollToCenterAction` |
| Extend Selection (`EditorSelectWord`) | ⌥↑ | ✅ | Command::ExpandSelection (gopls selectionRange) |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.SelectWordAtCaretAction` |
| Show Gutter Icon Tooltip (Accessibility) (`EditorShowGutterIconTooltip`) | ⌥⇧6, T | ❌ |  | accessibility | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ShowGutterIconTooltipAction` |
| Split Line (`EditorSplitLine`) | ⌘↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.SplitLineAction` |
| Start New Line (`EditorStartNewLine`) | ⇧↩ | ✅ | editor.rs start_new_line (⇧Enter) |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.StartNewLineAction` |
| Start New Line Before Current (`EditorStartNewLineBefore`) | ⌘⌥↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.StartNewLineBeforeAction` |
| Tab (`EditorTab`) | Tab | ✅ | egui TextEdit + editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.TabAction` |
| Move Caret to Text End (`EditorTextEnd`) | ⌘End | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.TextEndAction` |
| Move Caret to Text End with Selection (`EditorTextEndWithSelection`) | ⌘⇧End | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.TextEndWithSelectionAction` |
| Move Caret to Text Start (`EditorTextStart`) | ⌘Home | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.TextStartAction` |
| Move Caret to Text Start with Selection (`EditorTextStartWithSelection`) | ⌘⇧Home | 🟡 | TextEdit ⌘↑/⌘↓ only | ⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.TextStartWithSelectionAction` |
| Toggle Case (`EditorToggleCase`) | ⌘⇧U | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ToggleCaseAction` |
| Column Selection Mode (`EditorToggleColumnMode`) | ⇧⌘8 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ToggleColumnModeAction` |
| Toggle Insert/Overwrite (`EditorToggleInsertState`) | Insert | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ToggleInsertStateAction` |
| Shrink Selection (`EditorUnSelectWord`) | ⌥↓ | ✅ | Command::ShrinkSelection |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.UnselectWordAtCaretAction` |
| Unindent Line or Selection (`EditorUnindentSelection`) | ⇧Tab | 🟡 | editor Tab handling | ⇧Tab unindent not verified | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.UnindentSelectionAction` |
| Up (`EditorUp`) | ↑ / ⌃P | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretUpAction` |
| Up with Selection (`EditorUpWithSelection`) | ⇧↑ | ✅ | TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.MoveCaretUpWithSelectionAction` |
| Emoji \\\\ Symbols (`EmojiAndSymbols`) | ⌃⌘Space | n/a |  | macOS system | intellij-community (Apache 2.0): `com.intellij.ide.actions.MacEmojiAndSymbolsInputAction` |
| Expand All (`ExpandAll`) | ⌘NumPad+ / ⌘= | 🟡 | Command::CollapseAll/ExpandAll | shortcut differs from GoLand | intellij-community (Apache 2.0): `com.intellij.ide.actions.ExpandAllAction` |
| Expand All (`ExpandAllRegions`) | ⌘⇧NumPad+ / ⌘⇧= | ✅ | Command::CollapseAll/ExpandAll |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllRegionsAction` |
| 1 (`ExpandAllToLevel1`) | ⌘⌥NumPad*, 1 / ⌘⌥NumPad*, Numpad1 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllToLevel1Action` |
| 2 (`ExpandAllToLevel2`) | ⌘⌥NumPad*, 2 / ⌘⌥NumPad*, Numpad2 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllToLevel2Action` |
| 3 (`ExpandAllToLevel3`) | ⌘⌥NumPad*, 3 / ⌘⌥NumPad*, Numpad3 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllToLevel3Action` |
| 4 (`ExpandAllToLevel4`) | ⌘⌥NumPad*, 4 / ⌘⌥NumPad*, Numpad4 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllToLevel4Action` |
| 5 (`ExpandAllToLevel5`) | ⌘⌥NumPad*, 5 / ⌘⌥NumPad*, Numpad5 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandAllToLevel5Action` |
| Expand Component (`ExpandExpandableComponent`) | ⇧↩ / ⌘NumPad+ / ⌘= | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ExpandableActions$Expand` |
| Expand Live Template by Tab (`ExpandLiveTemplateByTab`) | Tab | ✅ | templates.rs (Tab, placeholders) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.template.impl.editorActions.ExpandLiveTemplateByTabAction` |
| Expand (`ExpandRegion`) | ⌘NumPad+ / ⌘= | ✅ | Command::CollapseRegion/ExpandRegion |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandRegionAction` |
| Expand Recursively (`ExpandRegionRecursively`) | ⌘⌥NumPad+ / ⌘⌥= | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandRegionRecursivelyAction` |
| 1 (`ExpandToLevel1`) | ⌘NumPad*, 1 / ⌘NumPad*, Numpad1 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandToLevel1Action` |
| 2 (`ExpandToLevel2`) | ⌘NumPad*, 2 / ⌘NumPad*, Numpad2 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandToLevel2Action` |
| 3 (`ExpandToLevel3`) | ⌘NumPad*, 3 / ⌘NumPad*, Numpad3 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandToLevel3Action` |
| 4 (`ExpandToLevel4`) | ⌘NumPad*, 4 / ⌘NumPad*, Numpad4 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandToLevel4Action` |
| 5 (`ExpandToLevel5`) | ⌘NumPad*, 5 / ⌘NumPad*, Numpad5 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.folding.impl.actions.ExpandToLevel5Action` |
| Parent Directory (`FileChooser.GoToParent`) | ⌘↑ | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.GoToParentDirectoryAction` |
| Root Directory (`FileChooser.GoToRoot`) | ⌘/ | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.GoToRootDirectoryAction` |
| Desktop Directory (`FileChooser.GotoDesktop`) | ⌘D | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.GotoDesktopDirAction` |
| Home Directory (`FileChooser.GotoHome`) | ⌘1 | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.GotoHomeAction` |
| Module Directory (`FileChooser.GotoModule`) | ⌘3 | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0) |
| Project Directory (`FileChooser.GotoProject`) | ⌘2 | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.GotoProjectDirAction` |
| New Directory… (`FileChooser.NewFolder`) | ⌥Insert / ⌘N | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.NewFolderAction` |
| Show/Hide Path Input Field (`FileChooser.TogglePathBar`) | ⌘P | n/a |  | macOS native file dialogs are used | intellij-community (Apache 2.0): `com.intellij.openapi.fileChooser.actions.TogglePathShowingAction` |
| Cyclic Expand Word (Backward) (`HippieBackwardCompletion`) | ⌥⇧/ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.completion.actions.HippieBackwardCompletionAction` |
| Cyclic Expand Word (`HippieCompletion`) | ⌥/ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.completion.actions.HippieCompletionAction` |
| Insert Live Template… (`InsertLiveTemplate`) | ⌘J | ❌ |  | templates expand by abbreviation only | intellij-community (Apache 2.0): `com.intellij.codeInsight.template.impl.actions.ListTemplatesAction` |
| Select First Row (`List-selectFirstRow`) | ⌥↑ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ListActions$Home` |
| Extend Selection to First Row (`List-selectFirstRowExtendSelection`) | ⌥⇧↑ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ListActions$ShiftHome` |
| Select Last Row (`List-selectLastRow`) | ⌥↓ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ListActions$End` |
| Extend Selection to Last Row (`List-selectLastRowExtendSelection`) | ⌥⇧↓ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.ListActions$ShiftEnd` |
| Move Element Left (`MoveElementLeft`) | ⌘⌥⇧← | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveLeftRight.MoveElementLeftAction` |
| Move Element Right (`MoveElementRight`) | ⌘⌥⇧→ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveLeftRight.MoveElementRightAction` |
| Move Line Down (`MoveLineDown`) | ⌥⇧↓ | ✅ | Command::MoveLineUp/Down |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveUpDown.MoveLineDownAction` |
| Move Line Up (`MoveLineUp`) | ⌥⇧↑ | ✅ | Command::MoveLineUp/Down |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveUpDown.MoveLineUpAction` |
| Move Statement Down (`MoveStatementDown`) | ⌘⇧↓ | ❌ |  | moves lines only, not whole statements | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveUpDown.MoveStatementDownAction` |
| Move Statement Up (`MoveStatementUp`) | ⌘⇧↑ | ❌ |  | moves lines only, not whole statements | intellij-community (Apache 2.0): `com.intellij.codeInsight.editorActions.moveUpDown.MoveStatementUpAction` |
| Next Parameter (`NextParameter`) | Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.NextParameterAction` |
| Next Template Variable or Finish In-Place Refactoring (`NextTemplateVariable`) | Tab / ↩ | ✅ | templates.rs (Tab, placeholders) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.template.impl.actions.NextVariableAction` |
| Paste from History… (`PasteMultiple`) | ⌘⇧V / ⌘⇧Insert | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.PasteFromHistoryAction` |
| Prev Parameter (`PrevParameter`) | ⇧Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.PrevParameterAction` |
| Previous Template Variable (`PreviousTemplateVariable`) | ⇧Tab | ✅ | templates.rs (Tab, placeholders) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.template.impl.actions.PreviousVariableAction` |
| Select All Occurrences (`SelectAllOccurrences`) | ⌘⌃G | ✅ | Command::SelectAllOccurrences |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.SelectAllOccurrencesAction` |
| Add Selection for Next Occurrence (`SelectNextOccurrence`) | ⌃G | ✅ | Command::SelectNextOccurrence |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.SelectNextOccurrenceAction` |
| Type-Matching (`SmartTypeCompletion`) | ⌃⇧Space | ❌ |  | gopls completion only | intellij-community (Apache 2.0): `com.intellij.codeInsight.completion.actions.SmartCodeCompletionAction` |
| Surround With… (`SurroundWith`) | ⌘⌥T | ❌ |  | templates expand by abbreviation only | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.SurroundWithAction` |
| Surround with Live Template… (`SurroundWithLiveTemplate`) | ⌘⌥J | ❌ |  | templates expand by abbreviation only | intellij-community (Apache 2.0): `com.intellij.codeInsight.template.impl.actions.SurroundWithTemplateAction` |
| Unselect Occurrence (`UnselectPreviousOccurrence`) | ⌃⇧G | ✅ | Command::UnselectOccurrence |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.UnselectPreviousOccurrenceAction` |
| Unwrap/Remove… (`Unwrap`) | ⌘⇧⌦ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.unwrap.UnwrapAction` |

## Code assistance

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Inspect Code with Editor Settings (`CodeInspection.OnEditor`) | ⌥⇧I | 🟡 | gopls + staticcheck diagnostics, Problems window | no Inspect Code action/profile | intellij-community (Apache 2.0): `com.intellij.codeInspection.actions.CodeInspectionOnEditorAction` |
| Type Info (`ExpressionTypeInfo`) | ⌃⇧P | ✅ | Command::ExpressionType (⌃⇧P) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.ShowExpressionTypeAction` |
| External Documentation (`ExternalJavaDoc`) | ⇧F1 | ❌ |  | no pkg.go.dev link action | intellij-community (Apache 2.0): `com.intellij.ide.actions.ExternalJavaDocAction` |
| Generate… (`Generate`) | ⌘N / ⌃↩ | ✅ | Command::Generate (constructor/getters/setters/json tags) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.GenerateAction` |
| Implement Methods… (`ImplementMethods`) | ⌃I | ❌ |  | gopls "stub methods" is reachable via ⌥Enter only | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.ImplementMethodsAction` |
| Optimize Imports (`OptimizeImports`) | ⌃⌥O | ✅ | Command::OptimizeImports |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.actions.OptimizeImportsAction` |
| Override Methods… (`OverrideMethods`) | ⌃O | ❌ |  | gopls "stub methods" is reachable via ⌥Enter only | intellij-community (Apache 2.0): `com.intellij.codeInsight.generation.actions.OverrideMethodsAction` |
| Parameter Info (`ParameterInfo`) | ⌘P | ✅ | Command::ParameterInfo (signatureHelp) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.ShowParameterInfoAction` |
| Configure Current File Analysis… (`PopupHector`) | ⌘⌥⇧H | 🟡 | gopls + staticcheck diagnostics, Problems window | no Inspect Code action/profile | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.ConfigureHighlightingLevelAction` |
| Show Quick Actions Popup (`QuickActionPopup`) | ⌘⌥↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ui.switcher.ShowQuickActionPopupAction` |
| Quick Definition (`QuickImplementations`) | ⌥Space / ⌘Y | ❌ |  | no Quick Definition popup | intellij-community (Apache 2.0): `com.intellij.codeInsight.hint.actions.ShowImplementationsAction` |
| Quick Documentation (`QuickJavaDoc`) | F1 / ⌃J | ✅ | Command::QuickDoc (F1/⌃J) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.documentation.actions.ShowQuickDocInfoAction` |
| Reformat Code (`ReformatCode`) | ⌘⌥L | ✅ | Command::Reformat (gopls formatting) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.actions.ReformatCodeAction` |
| RunInspection (`RunInspection`) | ⌘⇧⌥I | 🟡 | gopls + staticcheck diagnostics, Problems window | no Inspect Code action/profile | intellij-community (Apache 2.0): `com.intellij.codeInspection.actions.RunInspectionAction` |
| Error Description (`ShowErrorDescription`) | ⌘F1 | 🟡 | hover tooltip on squiggles | ⌘F1 not mapped | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.actions.ShowErrorDescriptionAction` |
| Show Context Actions (`ShowIntentionActions`) | ⌥↩ | ✅ | Command::ShowIntentions (⌥Enter, gopls code actions + intentions.rs) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.intention.actions.ShowIntentionActionsAction` |
| Reformat File… (`ShowReformatFileDialog`) | ⌘⇧⌥L | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.actions.ShowReformatFileDialog` |
| SwitchHeaderSource (`SwitchHeaderSource`) | F10 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0) |
| Toggle Rendered View (`ToggleRenderedDocPresentation`) | ⌃⌥Q | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.documentation.render.ToggleRenderedDocPresentationAction` |

## Navigation

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Back (`Back`) | ⌘[ / ⌘⌥← | ✅ | Command::Back/Forward |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.BackAction` |
| Call Hierarchy (`CallHierarchy`) | ⌃⌥H | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.hierarchy.actions.BrowseCallHierarchyAction` |
| Close Active Tab (`CloseActiveTab`) | ⌃⇧F4 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CloseActiveTabAction` |
| Close Tab (`CloseContent`) | ⌘W | ✅ | Command::CloseTab |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CloseAction` |
| Copy Paths (`CopyPaths`) | ⌘⇧C | 🟡 | Usages popup / Find popup "Copy Path" | ⌘⇧C not mapped | intellij-community (Apache 2.0): `com.intellij.ide.actions.CopyPathsAction` |
| Copy Reference (`CopyReference`) | ⌘⌥⇧C | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CopyReferenceAction` |
| Jump to Source (`EditSource`) | ⌘↓ / F4 | ✅ | ⌘↓/F4 → Command::GoToDefinition |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.EditSourceAction` |
| Open Tab in New Window (`EditSourceInNewWindow`) | ⇧F4 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.EditSourceInNewWindowAction` |
| File Structure (`FileStructurePopup`) | ⌘F12 | ✅ | Command::FileStructure (also Markdown headings) |  | intellij-community (Apache 2.0) |
| Forward (`Forward`) | ⌘] / ⌘⌥→ | ✅ | Command::Back/Forward |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ForwardAction` |
| Find Action… (`GotoAction`) | ⌘⇧A | ✅ | Command::GotoAction |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoActionAction` |
| GotoBookmark0 (`GotoBookmark0`) | ⌃0 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark1 (`GotoBookmark1`) | ⌃1 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark2 (`GotoBookmark2`) | ⌃2 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark3 (`GotoBookmark3`) | ⌃3 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark4 (`GotoBookmark4`) | ⌃4 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark5 (`GotoBookmark5`) | ⌃5 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark6 (`GotoBookmark6`) | ⌃6 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark7 (`GotoBookmark7`) | ⌃7 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark8 (`GotoBookmark8`) | ⌃8 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| GotoBookmark9 (`GotoBookmark9`) | ⌃9 | ✅ | Command::GotoNumberedBookmark |  | intellij-community (Apache 2.0) |
| Go to Class… (`GotoClass`) | ⌘O | ✅ | Command::GoToClass (Search Everywhere › Types) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoClassAction` |
| Custom Folding… (`GotoCustomRegion`) | ⌘⌥. | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.lang.customFolding.GotoCustomRegionAction` |
| Go to Declaration or Usages (`GotoDeclaration`) | ⌘B | ✅ | Command::GoToDefinition (⌘B, ⌘-click; on a declaration shows usages) |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.GotoDeclarationAction` |
| Go to File… (`GotoFile`) | ⌘⇧O | ✅ | Command::GoToFile |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoFileAction` |
| Go to Implementation(s) (`GotoImplementation`) | ⌘⌥B | ✅ | Command::GoToImplementation + gutter Ⓘ icons |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.GotoImplementationAction` |
| Go to Line:Column… (`GotoLine`) | ⌘L | ✅ | Command::GotoLine |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoLineAction` |
| Next Highlighted Usage (`GotoNextElementUnderCaretUsage`) | ⌃⌥↓ | ✅ | Command::NextUsageUnderCaret/PrevUsageUnderCaret |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.actions.GotoNextElementUnderCaretUsageAction` |
| Next Highlighted Error (`GotoNextError`) | F2 | ✅ | Command::NextError/PreviousError |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.actions.GotoNextErrorAction` |
| Previous Highlighted Usage (`GotoPrevElementUnderCaretUsage`) | ⌃⌥↑ | ✅ | Command::NextUsageUnderCaret/PrevUsageUnderCaret |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.actions.GotoPrevElementUnderCaretUsageAction` |
| Previous Highlighted Error (`GotoPreviousError`) | ⇧F2 | ✅ | Command::NextError/PreviousError |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.daemon.impl.actions.GotoPreviousErrorAction` |
| Related Symbol… (`GotoRelated`) | ⌃⌘↑ | ✅ | Command::GotoRelated (x.go ↔ x_test.go) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoRelatedSymbolAction` |
| Go to Super Method (`GotoSuperMethod`) | ⌘U | 🟡 | gutter Ⓘ↑ "implements" icons | ⌘U not mapped | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.GotoSuperAction` |
| Go to Symbol… (`GotoSymbol`) | ⌘⌥O | ✅ | Command::GoToSymbol |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.GotoSymbolAction` |
| Go to Test (`GotoTest`) | ⌘⇧T | 🟡 | Command::GotoRelated | ⌘⇧T not mapped; no "create test" choice | intellij-community (Apache 2.0): `com.intellij.testIntegration.GotoTestOrCodeAction` |
| Go to Type Declaration (`GotoTypeDeclaration`) | ⌘⇧B / ⌃⇧B | ✅ | Command::GoToTypeDeclaration |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.GotoTypeDeclarationAction` |
| Last Edit Location (`JumpToLastChange`) | ⌘⇧⌫ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.JumpToLastEditAction` |
| Next Method (`MethodDown`) | ⌃⇧↓ | ✅ | Command::MethodDown/MethodUp |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.MethodDownAction` |
| Method Hierarchy (`MethodHierarchy`) | ⌘⇧H | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.hierarchy.actions.BrowseMethodHierarchyAction` |
| Next Method Overload (`MethodOverloadSwitchDown`) | ⌥↓ | n/a |  | Go has no overloads | intellij-community (Apache 2.0) |
| Previous Method Overload (`MethodOverloadSwitchUp`) | ⌥↑ | n/a |  | Go has no overloads | intellij-community (Apache 2.0) |
| Previous Method (`MethodUp`) | ⌃⇧↑ | ✅ | Command::MethodDown/MethodUp |  | intellij-community (Apache 2.0): `com.intellij.codeInsight.navigation.actions.MethodUpAction` |
| Select Next Tab in Multi-Editor File (`NextEditorTab`) | ⌃⇧→ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.fileEditor.impl.SelectNextEditorTabAction` |
| Go to Next Splitter (`NextSplitter`) | ⌥Tab | ✅ | Command::NextSplitter/PrevSplitter |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SplitterAction$Goto$Next` |
| Select Next Tab (`NextTab`) | ⌘⇧] / ⌃→ | ✅ | Command::NextTab/PreviousTab (⌘⇧]/[, ⌃→/⌃←) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.NextTabAction` |
| Open in Right Split (`OpenInRightSplit`) | ⇧↩ | 🟡 | Command::SplitRight | not from lists with ⇧Enter | intellij-community (Apache 2.0): `com.intellij.ide.actions.OpenInRightSplitAction` |
| Go to Previous Splitter (`PrevSplitter`) | ⌥⇧Tab | ✅ | Command::NextSplitter/PrevSplitter |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SplitterAction$Goto$Previous` |
| Select Previous Tab in Multi-Editor File (`PreviousEditorTab`) | ⌃⇧← | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.fileEditor.impl.SelectPreviousEditorTabAction` |
| Select Previous Tab (`PreviousTab`) | ⌘⇧[ / ⌃← | ✅ | Command::NextTab/PreviousTab (⌘⇧]/[, ⌃→/⌃←) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.PreviousTabAction` |
| Recent Files (`RecentFiles`) | ⌘E | ✅ | Command::RecentFiles |  | intellij-community (Apache 2.0) |
| Recent Locations (`RecentLocations`) | ⌘⇧E | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.RecentLocationsAction` |
| Select In… (`SelectIn`) | ⌥F1 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SelectInAction` |
| Show Bookmarks… (`ShowBookmarks`) | ⌘F3 | 🟡 | Bookmarks tool window (⌘F3) | not a popup | intellij-community (Apache 2.0) |
| File Path (`ShowFilePath`) | ⌘⌥F12 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ShowFilePathAction` |
| Jump to Navigation Bar (`ShowNavBar`) | ⌘↑ / ⌥Home | 🟡 | Command::ShowNavBar (files of the current folder) | no breadcrumb bar popup | intellij-community (Apache 2.0) |
| Go to Mnemonic… (`ShowTypeBookmarks`) | ⌘⌥F3 | ❌ |  |  | intellij-community (Apache 2.0) |
| Open in Split with Chooser… (`SplitChooser`) | ⌥⇧↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction` |
| Duplicate (`SplitChooser.Duplicate`) | ⌘↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction$Key$Duplicate` |
| Next Split (`SplitChooser.NextWindow`) | Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction$Key$NextWindow` |
| Previous Split (`SplitChooser.PreviousWindow`) | ⇧Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction$Key$PreviousWindow` |
| Split (`SplitChooser.Split`) | ↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction$Key$Split` |
| Without Split (`SplitChooser.SplitCenter`) | Space | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.InteractiveSplitAction$Key$SplitCenter` |
| Switcher (`Switcher`) | ⌃Tab / ⌃⇧Tab | ✅ | project/switcher.rs (⌃Tab/⌃⇧Tab) |  | intellij-community (Apache 2.0) |
| Iterate Recent Files (`SwitcherIterateItems`) | ⌘E | ❌ |  |  | intellij-community (Apache 2.0) |
| Toggle Changed Only Files (`SwitcherRecentEditedChangedToggleCheckBox`) | ⌘E | ❌ |  |  | intellij-community (Apache 2.0) |
| Toggle Bookmark (`ToggleBookmark`) | F3 | ✅ | Command::ToggleBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 0 (`ToggleBookmark0`) | ⌃⇧0 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 1 (`ToggleBookmark1`) | ⌃⇧1 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 2 (`ToggleBookmark2`) | ⌃⇧2 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 3 (`ToggleBookmark3`) | ⌃⇧3 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 4 (`ToggleBookmark4`) | ⌃⇧4 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 5 (`ToggleBookmark5`) | ⌃⇧5 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 6 (`ToggleBookmark6`) | ⌃⇧6 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 7 (`ToggleBookmark7`) | ⌃⇧7 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 8 (`ToggleBookmark8`) | ⌃⇧8 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark 9 (`ToggleBookmark9`) | ⌃⇧9 | ✅ | Command::ToggleNumberedBookmark |  | intellij-community (Apache 2.0) |
| Toggle Bookmark Mnemonic… (`ToggleBookmarkWithMnemonic`) | ⌥F3 | ❌ |  |  | intellij-community (Apache 2.0) |
| Type Hierarchy (`TypeHierarchy`) | ⌃H | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.hierarchy.actions.BrowseTypeHierarchyAction` |
| Show Source (`ViewSource`) | ⌘↩ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ViewSourceAction` |

## Search

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Find… (`Find`) | ⌘F | ✅ | Command::Find (find bar) |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.IncrementalFindAction` |
| Find in Files… (`FindInPath`) | ⌘⇧F | ✅ | project/findpopup.rs (⇧⌘F) |  | intellij-community (Apache 2.0): `com.intellij.find.actions.FindInPathAction` |
| Find Next / Move to Next Occurrence (`FindNext`) | ⌘G | ✅ | Command::FindNext/FindPrevious (⌘G/⇧⌘G) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SearchAgainAction` |
| Find Previous / Move to Previous Occurrence (`FindPrevious`) | ⌘⇧G | ✅ | Command::FindNext/FindPrevious (⌘G/⇧⌘G) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.SearchBackAction` |
| Find Usages (`FindUsages`) | ⌥F7 | ✅ | Command::FindUsages (Find tool window) |  | intellij-community (Apache 2.0): `com.intellij.find.actions.FindUsagesAction` |
| Find Usages in File (`FindUsagesInFile`) | ⌘F7 | 🟡 | automatic usage highlights (documentHighlight) | ⌘F7/⇧⌘F7 not mapped | intellij-community (Apache 2.0): `com.intellij.find.actions.FindUsagesInFileAction` |
| Highlight Usages in File (`HighlightUsagesInFile`) | ⌘⇧F7 | 🟡 | automatic usage highlights (documentHighlight) | ⌘F7/⇧⌘F7 not mapped | intellij-community (Apache 2.0): `com.intellij.codeInsight.highlighting.actions.HighlightUsagesAction` |
| Next Occurrence (`NextOccurence`) | ⌘⌥↓ | ❌ |  | Find window has no next/previous occurrence keys | intellij-community (Apache 2.0): `com.intellij.ide.actions.NextOccurenceAction` |
| Previous Occurrence (`PreviousOccurence`) | ⌘⌥↑ | ❌ |  | Find window has no next/previous occurrence keys | intellij-community (Apache 2.0): `com.intellij.ide.actions.PreviousOccurenceAction` |
| Replace… (`Replace`) | ⌘R | ✅ | Command::Replace |  | intellij-community (Apache 2.0): `com.intellij.openapi.editor.actions.ReplaceAction` |
| Replace in Files… (`ReplaceInPath`) | ⌘⇧R | ✅ | project/findpopup.rs (⇧⌘R) |  | intellij-community (Apache 2.0): `com.intellij.find.actions.ReplaceInPathAction` |
| Complete Command (`SearchEverywhere.CompleteCommand`) | Tab | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Next Group Element (`SearchEverywhere.NavigateToNextGroup`) | PgDn / ⌘↓ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Prev Group Element (`SearchEverywhere.NavigateToPrevGroup`) | PgUp / ⌘↑ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Next Tab (`SearchEverywhere.NextTab`) | Tab | ✅ | Search Everywhere (Tab cycles tabs, Enter) |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Prev Tab (`SearchEverywhere.PrevTab`) | ⇧Tab | ✅ | Search Everywhere (Tab cycles tabs, Enter) |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Select Item (`SearchEverywhere.SelectItem`) | ↩ | ✅ | Search Everywhere (Tab cycles tabs, Enter) |  | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| ShowFilterPopup (`ShowFilterPopup`) | ⌃⌥F | ❌ |  |  | intellij-community (Apache 2.0) |
| Show Search History (`ShowSearchHistory`) | ⌥↓ | ✅ | Find popup history button |  | intellij-community (Apache 2.0): `com.intellij.find.actions.ShowSearchHistoryAction` |
| Find Usages Settings… (`ShowSettingsAndFindUsages`) | ⌘⇧⌥F7 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.find.actions.FindUsagesAction$ShowSettingsAndFindUsages` |
| Show Usages (`ShowUsages`) | ⌘⌥F7 | ✅ | project/usages.rs popup (⌘⌥F7) |  | intellij-community (Apache 2.0): `com.intellij.find.actions.ShowUsagesAction` |
| Text… (`TextSearchAction`) | ⌘⇧⌥E | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.find.impl.TextSearchContributor$Companion$TextSearchAction` |
| Search in Selection Only (`ToggleFindInSelection`) | ⌃⌥E | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.find.editorHeaderActions.ToggleFindInSelectionAction` |
| Show Import Statements (`UsageFiltering.Imports`) | ⌃I | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Show Read Access (`UsageFiltering.ReadAccess`) | ⌃R | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Show Write Access (`UsageFiltering.WriteAccess`) | ⌃W | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| UsageGrouping.Directory (`UsageGrouping.Directory`) | ⌃P | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.actions.GroupByDirectoryAction` |
| UsageGrouping.DirectoryStructure (`UsageGrouping.DirectoryStructure`) | ⌃D | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.actions.GroupByDirectoryStructureAction` |
| UsageGrouping.FileStructure (`UsageGrouping.FileStructure`) | ⌃S | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.UsageGroupingRuleProviderImpl$GroupByFileStructureAction` |
| UsageGrouping.FlattenModules (`UsageGrouping.FlattenModules`) | ⌃O | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.actions.FlattenModulesAction` |
| UsageGrouping.Module (`UsageGrouping.Module`) | ⌃M | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.actions.GroupByModuleTypeAction` |
| UsageGrouping.UsageType (`UsageGrouping.UsageType`) | ⌃T | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.usages.impl.actions.GroupByUsageTypeAction` |
| Include (`UsageView.Include`) | ⇧⌫ | ❌ |  | Find window has no grouping/filters | intellij-community (Apache 2.0): `com.intellij.ide.actions.exclusion.IncludeTreeNodeAction` |

## Refactor

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Change Signature… (`ChangeSignature`) | ⌘F6 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.ChangeSignatureAction` |
| Type Migration… (`ChangeTypeSignature`) | ⌘⇧F6 | ❌ |  |  | intellij-community (Apache 2.0) |
| Copy… (`CopyElement`) | F5 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.CopyElementAction` |
| Extract Method… (`ExtractMethod`) | ⌘⌥M | 🟡 | gopls extract code actions via ⌥Enter | no dedicated ⌘⌥M/⌘⌥V/⌘⌥C refactoring | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.ExtractMethodAction` |
| Inline… (`Inline`) | ⌘⌥N | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.InlineAction` |
| Introduce Constant… (`IntroduceConstant`) | ⌘⌥C | 🟡 | gopls extract code actions via ⌥Enter | no dedicated ⌘⌥M/⌘⌥V/⌘⌥C refactoring | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.IntroduceConstantAction` |
| Introduce Field… (`IntroduceField`) | ⌘⌥F | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.IntroduceFieldAction` |
| Introduce Parameter… (`IntroduceParameter`) | ⌘⌥P | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.IntroduceParameterAction` |
| Introduce Variable… (`IntroduceVariable`) | ⌘⌥V | 🟡 | gopls extract code actions via ⌥Enter | no dedicated ⌘⌥M/⌘⌥V/⌘⌥C refactoring | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.IntroduceVariableAction` |
| Move… (`Move`) | F6 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.MoveAction` |
| Refactor This… (`Refactorings.QuickListPopupAction`) | ⌃T | ❌ |  | ⌃T Refactor This popup missing | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.RefactoringQuickListPopupAction` |
| Rename… (`RenameElement`) | ⇧F6 | ✅ | Command::Rename (gopls rename) |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.RenameElementAction` |
| Safe Delete… (`SafeDelete`) | ⌘⌦ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.actions.SafeDeleteAction` |
| Show Options Popup for In-place Refactoring (`SelectVirtualTemplateElement`) | AltShiftO | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.refactoring.rename.inplace.SelectVirtualTemplateElement` |

## VCS / Git

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Directory (`ChangesView.GroupBy.Directory`) | ⌃P | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.actions.SetDirectoryChangesGroupingAction` |
| Module (`ChangesView.GroupBy.Module`) | ⌃M | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0) |
| Move to Another Changelist… (`ChangesView.Move`) | ⌘⇧M | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.actions.MoveChangesToAnotherListAction` |
| Edit Changelist… (`ChangesView.Rename`) | F2 / ShiftF6 | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.actions.RenameChangeListAction` |
| Rollback… (`ChangesView.Revert`) | ⌘⌥Z | ❌ |  | no rollback from Commit window / gutter | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.actions.RollbackAction` |
| Set Active Changelist (`ChangesView.SetDefault`) | ⌃Space | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.actions.SetDefaultChangeListAction` |
| Show Commit Options (`ChangesView.ShowCommitOptions`) | ⌃O | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.ShowCommitOptionsAction` |
| Compare with Same Repository Version (`Compare.SameVersion`) | ⌘D | 🟡 | Commit window diff (side-by-side) | ⌘D not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.CompareWithTheSameVersionAction` |
| Compare Files (`CompareTwoFiles`) | ⌘D | 🟡 | sleepgo diff <a> <b> | no in-IDE action | intellij-community (Apache 2.0): `com.intellij.diff.actions.CompareFilesAction` |
| Accept Left Side (`Diff.ApplyLeftSide`) | ⌃⌘→ | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Accept Right Side (`Diff.ApplyRightSide`) | ⌃⌘← | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Select Opposite Diff Pane (`Diff.FocusOppositePane`) | ⌃⇧Tab | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Compare Next File (`Diff.NextChange`) | ⌃⇧→ | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Compare Previous File (`Diff.PrevChange`) | ⌃⇧← | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Show Diff (`Diff.ShowDiff`) | ⌘D | 🟡 | Commit window diff (side-by-side) | ⌘D not mapped | intellij-community (Apache 2.0): `com.intellij.diff.actions.ShowDiffAction` |
| Show Diff Settings Popup… (`Diff.ShowSettingsPopup`) | ⌘⇧D | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Synchronize Selected (`DirDiffMenu.SynchronizeDiff`) | ↩ | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Synchronize All (`DirDiffMenu.SynchronizeDiff.All`) | ⌘↩ | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| New Branch… (`Git.CreateNewBranch`) | ⌘⌥N | ✅ | Command::NewBranch |  | intellij-community (Apache 2.0) |
| Git.New.Branch.In.Log (`Git.New.Branch.In.Log`) | ⌘⌥N | ❌ |  |  | intellij-community (Apache 2.0) |
| Git.Rename.Local.Branch (`Git.Rename.Local.Branch`) | F2 / ShiftF6 | ❌ |  |  | intellij-community (Apache 2.0) |
| Edit Commit Message… (`Git.Reword.Commit`) | F2 / ShiftF6 | ❌ |  |  | intellij-community (Apache 2.0) |
| Next Difference (`NextDiff`) | F7 | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Previous Difference (`PreviousDiff`) | ⇧F7 | ❌ |  | diff viewer is read-only | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Unshelve… (`ShelveChanges.UnshelveWithDialog`) | ⌘⇧U | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.shelf.UnshelveWithDialogAction` |
| Rename… (`ShelvedChanges.Rename`) | F2 / ShiftF6 | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.shelf.RenameShelvedChangeListAction` |
| Move Lines to Another Changelist… (`Vcs.MoveChangedLinesToChangelist`) | ⌘⇧M | ❌ |  | no changelists/shelf | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.ex.MoveChangesLineStatusAction` |
| VCS Operations Popup… (`Vcs.QuickListPopupAction`) | ⌃V | ✅ | Command::VcsQuickList (⌃V) |  | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.VcsQuickListPopupAction` |
| Rollback Lines (`Vcs.RollbackChangedLines`) | ⌘⌥Z | ❌ |  | no rollback from Commit window / gutter | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.ex.RollbackLineStatusAction` |
| Commit Message History (`Vcs.ShowMessageHistory`) | ⌃M | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.ShowMessageHistoryAction` |
| Amend Commit (`Vcs.ToggleAmendCommitMode`) | ⌃⌥M | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.vcs.commit.ToggleAmendCommitModeAction` |
| Show All Affected Files (`VcsHistory.ShowAllAffected`) | ⌘⌃A | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.annotate.ShowAllAffectedGenericAction` |
| Next Change (`VcsShowNextChangeMarker`) | ⇧⌃⌥↓ | ❌ |  | gutter change markers exist without navigation | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.ShowChangeMarkerAction$Next` |
| Previous Change (`VcsShowPrevChangeMarker`) | ⇧⌃⌥↑ | ❌ |  | gutter change markers exist without navigation | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.actions.ShowChangeMarkerAction$Prev` |

## Run / Debug

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Debug… (`ChooseDebugConfiguration`) | ⌃⌥D | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.ChooseDebugConfigurationPopupAction` |
| Run… (`ChooseRunConfiguration`) | ⌃⌥R | ✅ | Command::ChooseRunConfiguration (⌃⌥R) |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.ChooseRunConfigurationPopupAction` |
| Rebuild (`Compile`) | ⌘⇧F9 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0) |
| Build Project (`CompileDirty`) | ⌘F9 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0) |
| Debug (`Debug`) | ⌃D | ✅ | Command::Debug (⌃D) |  | intellij-community (Apache 2.0) |
| DebugClass (`DebugClass`) | ⌃⇧D | ✅ | Command::DebugContext (⌃⇧D) |  | intellij-community (Apache 2.0) |
| Edit Breakpoint (`EditBreakpoint`) | ⌘⇧F8 | ❌ |  | no conditional/temporary breakpoints or breakpoint dialog | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.EditBreakpointAction` |
| Evaluate Expression… (`EvaluateExpression`) | ⌥F8 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.EvaluateAction` |
| Force Refresh (`ForceRefresh`) | ⌘⌥⇧R | 🟡 | Project window Refresh button; file watcher reloads clean tabs and the tree, File Cache Conflict for edited tabs; sync on window activation | ⌘⌥Y not mapped | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Force Run to Cursor (`ForceRunToCursor`) | ⌘⌥F9 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ForceRunToCursorAction` |
| Force Step Into (`ForceStepInto`) | ⌥⇧F7 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ForceStepIntoAction` |
| Force Step Over (`ForceStepOver`) | ⌥⇧F8 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ForceStepOverAction` |
| Quick Evaluate Expression (`QuickEvaluateExpression`) | ⌘⌥F8 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.platform.debugger.impl.frontend.actions.QuickEvaluateAction` |
| Rerun (`Rerun`) | ⌘R | 🟡 | Run window rerun button | ⌘R is Replace in the editor (as in GoLand) — Run window key not mapped | intellij-community (Apache 2.0): `com.intellij.execution.runners.FakeRerunAction` |
| Rerun Tests (`RerunTests`) | ⌃⌘R / ⇧⌥R | 🟡 | Run window "rerun failed" | ⌃⌘R not mapped | intellij-community (Apache 2.0): `com.intellij.execution.runners.RerunTestsAction` |
| Resume Program (`Resume`) | ⌘⌥R / F9 | ✅ | Command::Resume (⌘⌥R/F9) |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ResumeAction` |
| Run (`Run`) | ⌃R | ✅ | Command::Run (⌃R) |  | intellij-community (Apache 2.0) |
| RunClass (`RunClass`) | ⌃⇧R | ✅ | Command::RunContext (⌃⇧R) |  | intellij-community (Apache 2.0) |
| Run to Cursor (`RunToCursor`) | ⌥f9 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.RunToCursorAction` |
| Show Execution Point (`ShowExecutionPoint`) | ⌥F10 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ShowExecutionPointAction` |
| Smart Step Into (`SmartStepInto`) | ⇧F7 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.SmartStepIntoAction` |
| Step Into (`StepInto`) | F7 | ✅ | Command::StepInto (F7) |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.StepIntoAction` |
| Step Out (`StepOut`) | ⇧F8 | ✅ | Command::StepOut (⇧F8) |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.StepOutAction` |
| Step Over (`StepOver`) | F8 | ✅ | Command::StepOver (F8) |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.StepOverAction` |
| Stop (`Stop`) | ⌘F2 | ✅ | Command::Stop (⌘F2) |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.StopAction` |
| Stop Background Processes… (`StopBackgroundProcesses`) | ⌘⇧F2 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.StopBackgroundProcessesAction` |
| Show Code Coverage Data (`SwitchCoverage`) | ⌘⌥F6 | ❌ |  | no coverage | intellij-community (Apache 2.0): `com.intellij.coverage.actions.SwitchCoverageSuiteAction` |
| Toggle Line Breakpoint (`ToggleLineBreakpoint`) | ⌘F8 | ✅ | Command::ToggleBreakpoint (⌘F8) |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ToggleLineBreakpointAction` |
| Toggle Temporary Line Breakpoint (`ToggleTemporaryLineBreakpoint`) | ⌘⇧⌥F8 | ❌ |  | no conditional/temporary breakpoints or breakpoint dialog | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ToggleTemporaryLineBreakpointAction` |
| View Breakpoints… (`ViewBreakpoints`) | ⌘⇧F8 | ❌ |  | no conditional/temporary breakpoints or breakpoint dialog | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.ViewBreakpointsAction` |
| XDebugger.AttachToProcess (`XDebugger.AttachToProcess`) | ⌥⇧F5 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.actions.AttachToProcessAction` |
| Jump To Type Source (`XDebugger.JumpToTypeSource`) | ⇧F4 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.ui.tree.actions.XJumpToTypeSourceAction` |
| New Watch… (`XDebugger.NewWatch`) | Insert | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.frame.actions.XNewWatchAction` |
| Set Value… (`XDebugger.SetValue`) | F2 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.xdebugger.impl.ui.tree.actions.XSetValueAction` |

## Terminal

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| ActivateTerminalToolWindow (`ActivateTerminalToolWindow`) | ⌥F12 | ✅ | Command::Activate(Terminal) (⌥F12) |  | intellij-community (Apache 2.0) |
| Send EOF (`SendEOF`) | ⌘D | 🟡 | terminal ⌃D goes to the shell | ⌘D in consoles not mapped | intellij-community (Apache 2.0): `com.intellij.execution.actions.EOFAction` |

## Tool Windows & Window

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| ActivateBookmarksToolWindow (`ActivateBookmarksToolWindow`) | ⌘2 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0) |
| ActivateCommitToolWindow (`ActivateCommitToolWindow`) | ⌘0 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.ui.ActivateCommitToolWindowAction` |
| Debug (`ActivateDebugToolWindow`) | ⌘5 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.ActivateDebugToolWindowAction` |
| Find (`ActivateFindToolWindow`) | ⌘3 | ✅ | Command::Activate(Find) (⌘3) |  | intellij-community (Apache 2.0): `com.intellij.find.actions.ActivateFindToolWindowAction` |
| ActivateNuGetToolWindow (`ActivateNuGetToolWindow`) | ⌘⌥7 | n/a |  | not Go (Java/.NET/C++) | intellij-community (Apache 2.0) |
| ActivateProblemsViewToolWindow (`ActivateProblemsViewToolWindow`) | ⌘6 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0) |
| ActivateProjectToolWindow (`ActivateProjectToolWindow`) | ⌘1 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0) |
| Run (`ActivateRunToolWindow`) | ⌘4 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0): `com.intellij.execution.actions.ActivateRunToolWindowAction` |
| ActivateServicesToolWindow (`ActivateServicesToolWindow`) | ⌘8 | 🟡 | ⌘8 → Docker (Services) | Services window lists Docker only | intellij-community (Apache 2.0) |
| ActivateStructureToolWindow (`ActivateStructureToolWindow`) | ⌘7 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0) |
| ActivateUnitTestsToolWindow (`ActivateUnitTestsToolWindow`) | ⌘⌥8 | 🟡 | Run window test tree | ⌘⌥8 not mapped | intellij-community (Apache 2.0) |
| ActivateVersionControlToolWindow (`ActivateVersionControlToolWindow`) | ⌘9 | ✅ | Command::Activate(..) (⌘1…⌘0) |  | intellij-community (Apache 2.0) |
| Exit (`Exit`) | ⌘Q | ✅ | native menu Quit (⌘Q) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ExitAction` |
| Focus Editor (`FocusEditor`) | Esc | 🟡 | Esc in tool windows | not a global action | intellij-community (Apache 2.0): `com.intellij.openapi.actionSystem.EmptyAction` |
| Hide Active Tool Window (`HideActiveWindow`) | ⇧Esc | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.HideToolWindowAction` |
| Hide All Tool Windows (`HideAllWindows`) | ⌘⇧F12 | ✅ | Command::HideAllToolWindows |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.HideAllToolWindowsAction` |
| Jump to Last Tool Window (`JumpToLastWindow`) | F12 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.JumpToLastWindowAction` |
| MaximizeToolWindow (`MaximizeToolWindow`) | ⌘⇧' | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.openapi.wm.impl.MaximizeToolWindowAction` |
| Minimize (`MinimizeCurrentWindow`) | ⌘M | ✅ | Command::MinimizeWindow (⌘M) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.MinimizeCurrentWindowAction` |
| Next Project Window (`NextProjectWindow`) | ⌘⌥` | ✅ | Command::NextProjectWindow/PreviousProjectWindow |  | intellij-community (Apache 2.0): `com.intellij.openapi.wm.impl.NextProjectWindow` |
| Activate Next Window (`NextWindow`) | ⌘` | ✅ | Command::NextProjectWindow/PreviousProjectWindow (⌘`) |  | intellij-community (Apache 2.0): `com.intellij.openapi.wm.impl.NextWindow` |
| Previous Project Window (`PreviousProjectWindow`) | ⌘⇧⌥` | 🟡 | Command::NextProjectWindow/PreviousProjectWindow | shortcut differs from GoLand | intellij-community (Apache 2.0): `com.intellij.openapi.wm.impl.PreviousProjectWindow` |
| Activate Previous Window (`PreviousWindow`) | ⌘⇧` | ✅ | Command::NextProjectWindow/PreviousProjectWindow (⌘`) |  | intellij-community (Apache 2.0): `com.intellij.openapi.wm.impl.PreviousWindow` |
| Reset IDE Scale (`ResetIdeScaleAction`) | ⌃⌥0 | ✅ | Command::ZoomInIde/ZoomOutIde/ResetIdeZoom |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ResetIdeScaleAction` |
| Stretch to Bottom (`ResizeToolWindowDown`) | ⌃⌥↓ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ResizeToolWindowAction$Down` |
| Stretch to Left (`ResizeToolWindowLeft`) | ⌃⌥← | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ResizeToolWindowAction$Left` |
| Stretch to Right (`ResizeToolWindowRight`) | ⌃⌥→ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ResizeToolWindowAction$Right` |
| Stretch to Top (`ResizeToolWindowUp`) | ⌃⌥↑ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ResizeToolWindowAction$Up` |
| Restore Current Layout (`RestoreDefaultLayout`) | ⇧F12 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.RestoreDefaultLayoutAction` |
| Group Services by Type (`ServiceView.GroupByContributor`) | ⌃T | ❌ |  |  | intellij-community (Apache 2.0) |
| Show Services Tree (`ServiceView.ShowServices`) | ⇧⌘T | ❌ |  |  | intellij-community (Apache 2.0) |
| Show List of Tabs (`ShowContent`) | ⌃⇧↓ | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ShowContentAction` |
| Toggle Full Screen Mode (`ToggleFullScreen`) | ⌘⌃F | ✅ | Command::ToggleFullScreen (⌃⌘F) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ToggleFullScreenAction` |
| Zoom (`ZoomCurrentWindow`) | ⌘⌃= | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ZoomCurrentWindowAction` |
| Zoom In IDE (`ZoomInIdeAction`) | ⌃⌥= | ✅ | Command::ZoomInIde/ZoomOutIde/ResetIdeZoom |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ZoomInIdeAction` |
| Zoom Out IDE (`ZoomOutIdeAction`) | ⌃⌥- | ✅ | Command::ZoomInIde/ZoomOutIde/ResetIdeZoom |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ZoomOutIdeAction` |

## Project Tree & Files

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Collapse Tree Node (`CollapseTreeNode`) | NumPad- | ❌ |  | tree has no keyboard navigation | intellij-community (Apache 2.0): `com.intellij.ide.actions.tree.CollapseTreeNodeAction` |
| Expand Tree Node (`ExpandTreeNode`) | NumPad+ | ❌ |  | tree has no keyboard navigation | intellij-community (Apache 2.0): `com.intellij.ide.actions.tree.ExpandTreeNodeAction` |
| Export to Text File (`ExportToTextFile`) | ⌃O | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ExportToTextFileAction` |
| Fully Expand Tree Node (`FullyExpandTreeNode`) | NumPad* | ❌ |  | tree has no keyboard navigation | intellij-community (Apache 2.0): `com.intellij.ide.actions.tree.FullyExpandTreeNodeAction` |
| New… (`NewElement`) | ⌘N / ⌃↩ | 🟡 | NewGoFile/NewDirectory in Project tree | ⌘N in editor is Generate; ⌃Enter mapped to Generate | intellij-community (Apache 2.0): `com.intellij.ide.actions.NewElementAction` |
| New in This Directory… (`NewElementSamePlace`) | ⌃⌥N | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.NewElementSamePlaceAction` |
| Scratch File (`NewScratchFile`) | ⌘⇧N | ✅ | Command::NewScratchFile (⌘⇧N) |  | intellij-community (Apache 2.0): `com.intellij.ide.scratch.ScratchFileActions$NewFileAction` |
| Refresh (`Refresh`) | ⌘R | 🟡 | Project window Refresh button; file watcher reloads clean tabs and the tree, File Cache Conflict for edited tabs; sync on window activation | ⌘⌥Y not mapped | intellij-community (Apache 2.0): `com.intellij.ide.actions.RefreshAction` |
| Save All (`SaveAll`) | ⌘S | 🟡 | Command::SaveAll (⌘S) | shortcut differs from GoLand | intellij-community (Apache 2.0): `com.intellij.ide.actions.SaveAllAction` |
| Reload All from Disk (`Synchronize`) | ⌘⌥Y | 🟡 | Project window Refresh button; file watcher reloads clean tabs and the tree, File Cache Conflict for edited tabs; sync on window activation | ⌘⌥Y not mapped | intellij-community (Apache 2.0): `com.intellij.ide.actions.SynchronizeAction` |
| TodoViewGroupByFlattenPackage (`TodoViewGroupByFlattenPackage`) | ⌃F | ❌ |  | TODO window has no grouping | intellij-community (Apache 2.0) |
| TodoViewGroupByShowModules (`TodoViewGroupByShowModules`) | ⌃M | ❌ |  | TODO window has no grouping | intellij-community (Apache 2.0) |
| TodoViewGroupByShowPackages (`TodoViewGroupByShowPackages`) | ⌃P | ❌ |  | TODO window has no grouping | intellij-community (Apache 2.0) |

## Settings

| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |
|---|---|---|---|---|---|
| Context Help (`ContextHelp`) | ⌘⇧F1 | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ContextHelpAction` |
| Quick Switch Scheme… (`QuickChangeScheme`) | ⌃` | 🟡 | Command::SwitchTheme (⌃`) | toggles dark/light instead of a scheme/keymap/view popup | intellij-community (Apache 2.0): `com.intellij.ide.actions.QuickChangeSchemesAction` |
| Project Structure… (`ShowProjectStructureSettings`) | ⌘; | 🟡 | Settings › Go (GOROOT/GOPATH/Modules) | ⌘; not mapped | intellij-community (Apache 2.0) |
| ShowSettings (`ShowSettings`) | ⌘, | ✅ | Command::Settings (⌘,) |  | intellij-community (Apache 2.0): `com.intellij.ide.actions.ShowSettingsAction` |

## Go plugin actions (proprietary `go-plugin`, no shortcut)

| Action | Status | SleepGo | Notes |
|---|---|---|---|
| Add Directory to Current Project (`GoAddContentRootFromGopath`) | ❌ |  |  |
| Add Method… (`GoAddMethodToInterfaceAction`) | ❌ |  |  |
| Base on This Declaration (`GoCallHierarchyPopupMenu.BaseOnThisDeclaration`) | ❌ |  |  |
| Constructor (`GoGenerateConstructorAction`) | ✅ | intentions.rs via ⌘N |  |
| Debug Saved Trace… (`GoReplayTraceAction`) | ❌ |  |  |
| Detach Directory… (`GoRemoveContentRootAction`) | ❌ |  |  |
| Dump Goroutines (`DlvDumpAction`) | ❌ |  | no goroutine view |
| Enable String() View (`DlvEnableStringViewAction`) | ❌ |  |  |
| Filter (`DlvFilterGoroutinesAction`) | ❌ |  |  |
| Getter (`GoGenerateGetterAction`) | ✅ | intentions.rs |  |
| Getter and Setter (`GoGenerateGetterSetterAction`) | ✅ | intentions.rs |  |
| Go File (`Go.NewGoFile`) | ✅ | Command::NewGoFile |  |
| Go Fmt File (`GoFmtFileAction`) | 🟡 | Reformat (gopls) per file | no explicit go fmt file action |
| Go Fmt Project (`GoFmtProjectAction`) | ✅ | Command::GoFmtProject |  |
| Go Generate File (`GoGenerateFileAction`) | 🟡 | Command::GoGenerate | runs ./..., not the file |
| Go Mod Tidy (`com.goide.vgo.actions.VgoTidyAction`) | ✅ | Command::GoModTidy |  |
| Go Mod Vendor (`com.goide.vgo.actions.VgoVendorAction`) | ❌ |  |  |
| Go Modules File (`Vgo.NewGoModFile`) | ❌ |  |  |
| Go Optimization (`ActivateGoOptimizationToolWindow`) | ❌ |  |  |
| Go Vet File (`GoVetFileAction`) | 🟡 | Command::GoVet | vets ./..., not the file |
| Go Workspace File (`Vgo.NewGoWorkFile`) | ❌ |  |  |
| Goimports File (`GoImportsFileAction`) | 🟡 | Optimize Imports (gopls) | no goimports action |
| Import… (`ImportPprofProfileAction`) | ❌ |  | profiler runs pprof but cannot import a profile |
| Introduce Type… (`GoIntroduceTypeAction`) | ❌ |  |  |
| Method (`GoGenerateMethodAction`) | ❌ |  |  |
| Open Core Dump… (`GoCoreDumpAction`) | ❌ |  |  |
| Open Directory as Project (`GoOpenProjectFromGopath`) | 🟡 | Open folder |  |
| Open Go Settings (`GoOpenSettings`) | ✅ | Command::SetupGoroot / Settings › Go |  |
| Playground (`GoOpenInPlaygroundAction`) | ❌ |  |  |
| Reset Hidden Goroutines (`DlvResetHiddenGoroutinesAction`) | ❌ |  |  |
| Rewind (`DlvRewindAction`) | ❌ |  |  |
| Run Escape Analysis (`GoEscapeAnalysisAction`) | ❌ |  |  |
| Setter (`GoGenerateSetterAction`) | ✅ | intentions.rs |  |
| Share in Playground (`GoShareInPlaygroundAction`) | ❌ |  |  |
| Show Pointer Addresses (`DlvShowPointerAddressesToggleAction`) | ❌ |  |  |
| Show Threads (`DlvToggleThreadsAction`) | ❌ |  |  |
| Show Types (`DlvShowTypesToggleAction`) | ❌ |  |  |
| Show Unreadable Variables (`DlvShowUnreadableVariablesAction`) | ❌ |  |  |
| Struct Fields from JSON (`GoGenerateStructFieldsFromJsonAction`) | ❌ |  |  |
| Sync Go Module (`com.goide.vgo.actions.VgoSyncAction`) | 🟡 | go mod download on open | no manual Sync action |
| Toggle Go Plugin Caching (`GoToggleCachingAction`) | n/a |  | GoLand internal |
| Type from JSON (`GoGenerateTypeFromJsonAction`) | ❌ |  |  |
| Update Syntax… (`GoSyntaxUpdateAction`) | n/a |  | GoLand internal |

Go plugin: ✅ 8 · 🟡 6 · ❌ 27 · n/a 2

## Tool windows

| Tool window | Status | SleepGo | Notes | Source |
|---|---|---|---|---|
| Project | ✅ | Project tree with sizes/times, git colors |  | proprietary (`cwm-plugin`) |
| Commit | 🟡 | Commit window | no changelists, amend, message history | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.ui.CommitToolWindowFactory` |
| Structure | ✅ | gopls documentSymbol |  | intellij-community (Apache 2.0): `com.intellij.ide.structureView.impl.StructureViewToolWindowFactory` |
| Bookmarks | ✅ |  |  | intellij-community (Apache 2.0): `com.intellij.ide.bookmark.ui.BookmarksViewFactory` |
| Run | ✅ | go run + test tree |  | registered in code (intellij-community) |
| Debug | 🟡 | frames, variables | no watches, evaluate, goroutines | registered in code (intellij-community) |
| Problems View | ✅ | gopls/staticcheck diagnostics |  | proprietary (`cwm-plugin`) |
| Terminal | ✅ | PTY + vt100; session tabs (Local, Local (2)…, ⌘T/⌘W, rename, closes when the shell ends), Find (⌘F, ↩/⇧↩, ⌘G), selection/copy, ⌘K Clear Buffer, ⌘A Select All, pixel-smooth scroll, wheel in less/vim, Option as Meta, blinking cursor (Settings › Tools › Terminal). Missing: split, move to editor, command completion, hyperlinks, type-ahead |  | intellij-community (Apache 2.0): `org.jetbrains.plugins.terminal.TerminalToolWindowFactory` |
| Version Control | 🟡 | Git log | no branches tree/filters | intellij-community (Apache 2.0): `com.intellij.openapi.vcs.changes.ui.ChangeViewToolWindowFactory` |
| Find | 🟡 | usages/results list | no grouping, preview or filters | registered in code (intellij-community) |
| TODO | 🟡 | TODO/FIXME list | no grouping | intellij-community (Apache 2.0): `com.intellij.ide.todo.TodoToolWindowFactory` |
| Services | 🟡 | Docker panel | Docker only; Kubernetes separate | registered in code (intellij-community) |
| Database | 🟡 | SQLite/PostgreSQL/MySQL via CLIs | no schema tree/editor | proprietary (`DatabaseTools`) |
| Coverage | ❌ |  |  | intellij-community (Apache 2.0): `com.intellij.coverage.view.CoverageToolWindowFactory` |
| Notifications | ❌ |  |  | proprietary (`cwm-plugin`) |
| AIAssistant | 🟡 | AI Chat (Claude Code CLI) | different provider | proprietary (`fullLine`) |
| Go Optimization | ❌ |  |  | proprietary (`go-plugin`) |
| Endpoints | ❌ |  |  | proprietary (`microservices-plugin`) |
| Pull Requests | ❌ |  |  | intellij-community (Apache 2.0): `org.jetbrains.plugins.github.pullrequest.ui.toolwindow.GHPRToolWindowFactory` |
| Merge Requests | ❌ |  |  | intellij-community (Apache 2.0): `org.jetbrains.plugins.gitlab.mergerequest.ui.toolwindow.GitLabToolWindowFactory` |
| make | ❌ |  | Makefile targets can only be run from the terminal | intellij-community (Apache 2.0): `com.jetbrains.lang.makefile.toolWindow.MakeToolWindowFactory` |
| Learn | n/a |  |  | intellij-community (Apache 2.0): `training.ui.LearnToolWindowFactory` |
| Backup and Sync History | n/a |  |  | intellij-community (Apache 2.0): `com.intellij.settingsSync.core.git.SettingsHistoryToolWindowFactory` |
| TypeScript | n/a |  |  | proprietary (`javascript-plugin`) |
| Remote Host | ❌ |  |  | proprietary (`webDeployment`) |
| File Transfer | ❌ |  |  | proprietary (`webDeployment`) |
| Database Changes | ❌ |  |  | proprietary (`DatabaseTools`) |
| Statistics Event Log | n/a |  |  | intellij-community (Apache 2.0): `com.intellij.platform.statistics.devkit.toolwindow.StatisticsEventLogToolWindowFactory` |
| EventQueue Watcher | n/a |  |  | intellij-community (Apache 2.0): `com.jetbrains.performancePlugin.ui.EventWatcherToolWindowFactory` |
| UI Theme Color Picker | n/a |  |  | proprietary (`cwm-plugin`) |
| Commit_Guest | n/a |  |  | intellij-community (Apache 2.0): `com.intellij.platform.vcs.frontend.split.FrontendLocalChangesToolWindowFactory` |

SleepGo extras with no GoLand tool window: Kubernetes, HTTP Client (GoLand: editor-based), Profiler (pprof), Package Diagram, Local History.

_GoLand has 3079 action descriptors in total; the 414 with a macOS shortcut are rated above, plus the Go plugin actions and tool windows. Most other actions belong to Java, JavaScript, database, Docker and other non-Go plugins._
