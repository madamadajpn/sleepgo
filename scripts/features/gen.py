#!/usr/bin/env python3
# Generates FEATURES.md: GoLand's macOS keymap actions, Go plugin actions and tool
# windows (data collected by collect.py from GoLand's descriptors/keymaps/bundles),
# each with SleepGo's status. Shortcut matches are checked against src/commands.rs.
import json, re, os, sys
from collections import OrderedDict, Counter

d = json.load(open('goland.json'))
eff, texts, acts = d['effective'], d['texts'], d['actions']
tws = json.load(open('toolwindows.json'))
SRC = os.path.expanduser('~/Projects/sleepgo/src')
cmds_src = open(f'{SRC}/commands.rs').read()

# --- SleepGo's registered shortcuts, normalized like GoLand's keystrokes -----------
KEY = {'OpenBracket': 'OPEN_BRACKET', 'CloseBracket': 'CLOSE_BRACKET', 'Backtick': 'BACK_QUOTE', 'Minus': 'MINUS',
       'Equals': 'EQUALS', 'Plus': 'EQUALS', 'Comma': 'COMMA', 'Period': 'PERIOD', 'Slash': 'SLASH', 'Backspace': 'BACK_SPACE',
       'Enter': 'ENTER', 'Tab': 'TAB', 'Space': 'SPACE', 'ArrowUp': 'UP', 'ArrowDown': 'DOWN', 'ArrowLeft': 'LEFT', 'ArrowRight': 'RIGHT'}
def norm(mods, key):
    m = set()
    for t in mods:
        t = t.lower()
        if t in ('meta', 'cmd', 'command'): m.add('meta')
        elif t in ('control', 'ctrl'): m.add('control')
        elif t == 'alt': m.add('alt')
        elif t == 'shift': m.add('shift')
    return ' '.join(sorted(m)) + '|' + key.upper()
def goland_norm(s):
    if ',' in s: return None
    toks = s.split(' ')
    return norm(toks[:-1], toks[-1])
sleep_keys = {}
for m in re.finditer(r'\(ks\(([^,]+),\s*Key::(\w+)\),\s*Command::(\w+)(?:\(([^)]*)\))?\)', cmds_src):
    mods = [x.strip() for x in m.group(1).split('|') if x.strip() != 'none']
    key = m.group(2)
    key = KEY.get(key, key[3:] if key.startswith('Num') else key)
    cmd = m.group(3) + (f'({m.group(4)})' if m.group(4) else '')
    sleep_keys.setdefault(cmd, set()).add(norm(mods, key))
# Keys handled inside the editor widget (editor.rs goland_editor_keys) or by egui's TextEdit.
EDITOR_KEYS = {'control|A', 'control|E', 'control|K', 'control|N', 'control|P', 'control|F', 'control|B',
               'shift|ENTER', 'control shift|J', 'control|M', 'alt meta|SLASH'}

# --- Status table: GoLand action -> (status, SleepGo implementation, what is missing) ---
Y, P, N, X = '✅', '🟡', '❌', 'n/a'
S = {}
def s(ids, status, impl='', note=''):
    for i in ids.split():
        S[i] = (status, impl, note)

# Editing basics: egui TextEdit + editor.rs
s('$Copy $Cut $Paste $SelectAll $Undo $Redo $Delete EditorBackSpace EditorDelete EditorEnter EditorEscape EditorTab', Y, 'egui TextEdit + editor.rs')
s('EditorLeft EditorRight EditorUp EditorDown EditorLeftWithSelection EditorRightWithSelection EditorUpWithSelection EditorDownWithSelection', Y, 'TextEdit caret; ⌃F/⌃B/⌃N/⌃P in editor.rs')
s('EditorLineStart EditorLineEnd EditorLineStartWithSelection EditorLineEndWithSelection', Y, '⌘←/⌘→ TextEdit, ⌃A/⌃E editor.rs')
s('EditorNextWord EditorPreviousWord EditorNextWordWithSelection EditorPreviousWordWithSelection', P, 'TextEdit ⌥←/⌥→', '⌃⌥F/⌃⌥B variants not mapped')
s('EditorPageUp EditorPageDown EditorPageUpWithSelection EditorPageDownWithSelection', Y, 'TextEdit')
s('EditorTextStart EditorTextEnd EditorTextStartWithSelection EditorTextEndWithSelection EditorMoveToPageTop EditorMoveToPageBottom EditorMoveToPageTopWithSelection EditorMoveToPageBottomWithSelection', P, 'TextEdit ⌘↑/⌘↓ only', '⌘Home/⌘End/⌘PgUp/⌘PgDn not mapped; ⌘↑/⌘↓ are taken by Nav Bar/Jump to Source as in GoLand')
s('EditorDeleteToWordStart EditorDeleteToWordEnd', P, 'TextEdit word delete', 'relies on egui behaviour, not verified for ⌥⌦')
s('EditorDeleteLine', Y, 'Command::DeleteLine')
s('EditorDuplicate', Y, 'Command::DuplicateLine')
s('CommentByLineComment', Y, 'Command::CommentLine')
s('CommentByBlockComment', P, 'editor.rs toggle_block_comment (⌥⌘/)', 'needs a selection; ⌃⇧/ and ⇧⌘/ variants not mapped')
s('MoveLineUp MoveLineDown', Y, 'Command::MoveLineUp/Down')
s('MoveStatementUp MoveStatementDown', N, '', 'moves lines only, not whole statements')
s('EditorSelectWord', Y, 'Command::ExpandSelection (gopls selectionRange)')
s('EditorUnSelectWord', Y, 'Command::ShrinkSelection')
s('EditorJoinLines', Y, 'editor.rs join_lines (⌃⇧J)')
s('EditorStartNewLine', Y, 'editor.rs start_new_line (⇧Enter)')
s('EditorStartNewLineBefore EditorSplitLine EditorCompleteStatement EditorToggleCase EditorToggleInsertState EditorToggleColumnMode EditorPasteSimple PasteMultiple HippieCompletion HippieBackwardCompletion AutoIndentLines', N)
s('EditorCutLineEnd', Y, 'editor.rs (⌃K)')
s('EditorMatchBrace', Y, 'editor.rs matching_brace (⌃M)')
s('EditorCodeBlockStart EditorCodeBlockEnd', Y, 'Command::CodeBlockStart/End')
s('EditorCodeBlockStartWithSelection EditorCodeBlockEndWithSelection', N, '', 'no selection variant')
s('EditorIndentSelection EditorUnindentSelection', P, 'editor Tab handling', '⇧Tab unindent not verified')
s('EditorAddCaretPerSelectedLine', N, '', 'multi-caret exists (⌃G, ⌥⇧click) but not per selected line')
s('SelectNextOccurrence', Y, 'Command::SelectNextOccurrence')
s('UnselectPreviousOccurrence', Y, 'Command::UnselectOccurrence')
s('SelectAllOccurrences', Y, 'Command::SelectAllOccurrences')
s('EditorScrollToCenter', N)
s('EditorIncreaseFontSizeGlobal', Y, 'Command::IncreaseFontSize')
s('EditorDecreaseFontSizeGlobal', Y, 'Command::DecreaseFontSize')
s('EditorChooseLookupItem EditorChooseLookupItemReplace', Y, 'completion popup (Enter/Tab)')
s('EditorChooseLookupItemDot', N)
s('CodeCompletion', Y, 'editor.rs ⌃Space → gopls completion')
s('SmartTypeCompletion ClassNameCompletion', N, '', 'gopls completion only')
s('ExpandLiveTemplateByTab NextTemplateVariable PreviousTemplateVariable', Y, 'templates.rs (Tab, placeholders)')
s('InsertLiveTemplate SurroundWithLiveTemplate SurroundWith', N, '', 'templates expand by abbreviation only')
s('ParameterInfo', Y, 'Command::ParameterInfo (signatureHelp)')
s('NextParameter PrevParameter', N)
s('QuickJavaDoc', Y, 'Command::QuickDoc (F1/⌃J)')
s('ExternalJavaDoc', N, '', 'no pkg.go.dev link action')
s('ExpressionTypeInfo', Y, 'Command::ExpressionType (⌃⇧P)')
s('QuickImplementations', N, '', 'no Quick Definition popup')
s('EditorContextInfo', N)
s('ShowErrorDescription', P, 'hover tooltip on squiggles', '⌘F1 not mapped')
s('ShowIntentionActions', Y, 'Command::ShowIntentions (⌥Enter, gopls code actions + intentions.rs)')
s('QuickActionPopup', N)
s('Generate', Y, 'Command::Generate (constructor/getters/setters/json tags)')
s('NewElement', P, 'NewGoFile/NewDirectory in Project tree', '⌘N in editor is Generate; ⌃Enter mapped to Generate')
s('ReformatCode', Y, 'Command::Reformat (gopls formatting)')
s('ShowReformatFileDialog', N)
s('OptimizeImports', Y, 'Command::OptimizeImports')
s('ImplementMethods OverrideMethods', N, '', 'gopls "stub methods" is reachable via ⌥Enter only')
s('Unwrap', N)
s('CollapseRegion ExpandRegion', Y, 'Command::CollapseRegion/ExpandRegion')
s('CollapseAllRegions ExpandAllRegions CollapseAll ExpandAll', Y, 'Command::CollapseAll/ExpandAll')
s('CollapseRegionRecursively ExpandRegionRecursively CollapseBlock CollapseSelection GotoCustomRegion', N)
s('ExpandAllToLevel1 ExpandAllToLevel2 ExpandAllToLevel3 ExpandAllToLevel4 ExpandAllToLevel5 ExpandToLevel1 ExpandToLevel2 ExpandToLevel3 ExpandToLevel4 ExpandToLevel5', N)
s('BraceOrQuoteOut', N)
s('EmojiAndSymbols', X, '', 'macOS system')
s('ToggleRenderedDocPresentation', N)
s('EditorFocusGutter EditorShowGutterIconTooltip', N, '', 'accessibility')
s('Console.Execute Console.Execute.Multiline Console.History.Browse Console.Open', X, '', 'IDE consoles (Java/scripting)')
s('MoveElementLeft MoveElementRight', N)
s('DumpLookupElementWeights', X, '', 'internal debug action')
s('FileChooser.GoToParent FileChooser.GoToRoot FileChooser.TogglePathBar FileChooser.GotoDesktop FileChooser.GotoHome FileChooser.GotoModule FileChooser.GotoProject FileChooser.NewFolder', X, '', 'macOS native file dialogs are used')
s('DuplicatesForm.SendToLeft DuplicatesForm.SendToRight ActivateNuGetToolWindow SwitchHeaderSource CompileDirty Compile', X, '', 'not Go (Java/.NET/C++)')
s('CloseGotItTooltip CodeFloatingToolbar.GotoNextMenu CodeFloatingToolbar.GotoPrevMenu', N, '', 'no Got It tooltips / floating code toolbar')
s('List-selectFirstRow List-selectLastRow List-selectFirstRowExtendSelection List-selectLastRowExtendSelection', N)

# Navigation
s('GotoDeclaration', Y, 'Command::GoToDefinition (⌘B, ⌘-click; on a declaration shows usages)')
s('GotoImplementation', Y, 'Command::GoToImplementation + gutter Ⓘ icons')
s('GotoTypeDeclaration', Y, 'Command::GoToTypeDeclaration')
s('GotoSuperMethod', P, 'gutter Ⓘ↑ "implements" icons', '⌘U not mapped')
s('GotoClass', Y, 'Command::GoToClass (Search Everywhere › Types)')
s('GotoFile', Y, 'Command::GoToFile')
s('GotoSymbol', Y, 'Command::GoToSymbol')
s('GotoAction', Y, 'Command::GotoAction')
s('GotoLine', Y, 'Command::GotoLine')
s('GotoRelated', Y, 'Command::GotoRelated (x.go ↔ x_test.go)')
s('GotoTest', P, 'Command::GotoRelated', '⌘⇧T not mapped; no "create test" choice')
s('Back Forward', Y, 'Command::Back/Forward')
s('RecentFiles', Y, 'Command::RecentFiles')
s('RecentLocations JumpToLastChange', N)
s('Switcher', Y, 'project/switcher.rs (⌃Tab/⌃⇧Tab)')
s('SwitcherIterateItems SwitcherRecentEditedChangedToggleCheckBox', N)
s('NextTab PreviousTab', Y, 'Command::NextTab/PreviousTab (⌘⇧]/[, ⌃→/⌃←)')
s('NextEditorTab PreviousEditorTab', N)
s('CloseContent', Y, 'Command::CloseTab')
s('CloseActiveTab', N)
s('NextSplitter PrevSplitter', Y, 'Command::NextSplitter/PrevSplitter')
s('OpenInRightSplit', P, 'Command::SplitRight', 'not from lists with ⇧Enter')
s('SplitChooser SplitChooser.Duplicate SplitChooser.NextWindow SplitChooser.PreviousWindow SplitChooser.Split SplitChooser.SplitCenter', N)
s('EditSource', Y, '⌘↓/F4 → Command::GoToDefinition')
s('EditSourceInNewWindow ViewSource', N)
s('ShowNavBar', P, 'Command::ShowNavBar (files of the current folder)', 'no breadcrumb bar popup')
s('MethodDown MethodUp', Y, 'Command::MethodDown/MethodUp')
s('MethodOverloadSwitchUp MethodOverloadSwitchDown', X, '', 'Go has no overloads')
s('GotoNextError GotoPreviousError', Y, 'Command::NextError/PreviousError')
s('GotoNextElementUnderCaretUsage GotoPrevElementUnderCaretUsage', Y, 'Command::NextUsageUnderCaret/PrevUsageUnderCaret')
s('FileStructurePopup', Y, 'Command::FileStructure (also Markdown headings)')
s('ShowBookmarks', P, 'Bookmarks tool window (⌘F3)', 'not a popup')
s('ToggleBookmark', Y, 'Command::ToggleBookmark')
s('ToggleBookmarkWithMnemonic ShowTypeBookmarks', N)
for k in range(10):
    s(f'ToggleBookmark{k}', Y, 'Command::ToggleNumberedBookmark')
    s(f'GotoBookmark{k}', Y, 'Command::GotoNumberedBookmark')
s('CallHierarchy TypeHierarchy MethodHierarchy', N)
s('SelectIn ShowFilePath CopyReference', N)
s('CopyPaths', P, 'Usages popup / Find popup "Copy Path"', '⌘⇧C not mapped')

# Search
s('Find', Y, 'Command::Find (find bar)')
s('Replace', Y, 'Command::Replace')
s('FindNext FindPrevious', Y, 'Command::FindNext/FindPrevious (⌘G/⇧⌘G)')
s('FindInPath', Y, 'project/findpopup.rs (⇧⌘F)')
s('ReplaceInPath', Y, 'project/findpopup.rs (⇧⌘R)')
s('ShowSearchHistory', Y, 'Find popup history button')
s('ToggleFindInSelection', N)
s('TextSearchAction', N)
s('FindUsages', Y, 'Command::FindUsages (Find tool window)')
s('ShowUsages', Y, 'project/usages.rs popup (⌘⌥F7)')
s('FindUsagesInFile HighlightUsagesInFile', P, 'automatic usage highlights (documentHighlight)', '⌘F7/⇧⌘F7 not mapped')
s('ShowSettingsAndFindUsages', N)
s('NextOccurence PreviousOccurence', N, '', 'Find window has no next/previous occurrence keys')
s('UsageView.Include UsageGrouping.Directory UsageGrouping.DirectoryStructure UsageGrouping.FileStructure UsageGrouping.FlattenModules UsageGrouping.Module UsageGrouping.UsageType UsageFiltering.ReadAccess UsageFiltering.WriteAccess UsageFiltering.Imports', N, '', 'Find window has no grouping/filters')
s('SearchEverywhere.CompleteCommand SearchEverywhere.NavigateToNextGroup SearchEverywhere.NavigateToPrevGroup', N)
s('SearchEverywhere.NextTab SearchEverywhere.PrevTab SearchEverywhere.SelectItem', Y, 'Search Everywhere (Tab cycles tabs, Enter)')
s('ShowFilterPopup', N)

# Refactor
s('RenameElement', Y, 'Command::Rename (gopls rename)')
s('ExtractMethod IntroduceVariable IntroduceConstant', P, 'gopls extract code actions via ⌥Enter', 'no dedicated ⌘⌥M/⌘⌥V/⌘⌥C refactoring')
s('IntroduceField IntroduceParameter Inline ChangeSignature ChangeTypeSignature SafeDelete Move CopyElement', N)
s('Refactorings.QuickListPopupAction', N, '', '⌃T Refactor This popup missing')
s('SelectVirtualTemplateElement', N)

# VCS / Git
s('Vcs.QuickListPopupAction', Y, 'Command::VcsQuickList (⌃V)')
s('Git.CreateNewBranch', Y, 'Command::NewBranch')
s('Git.New.Branch.In.Log Git.Rename.Local.Branch Git.Reword.Commit', N)
s('ChangesView.Revert Vcs.RollbackChangedLines', N, '', 'no rollback from Commit window / gutter')
s('ChangesView.Move ChangesView.Rename ChangesView.SetDefault Vcs.MoveChangedLinesToChangelist ChangesView.GroupBy.Directory ChangesView.GroupBy.Module ShelveChanges.UnshelveWithDialog ShelvedChanges.Rename', N, '', 'no changelists/shelf')
s('ChangesView.ShowCommitOptions Vcs.ToggleAmendCommitMode Vcs.ShowMessageHistory VcsHistory.ShowAllAffected', N)
s('VcsShowNextChangeMarker VcsShowPrevChangeMarker', N, '', 'gutter change markers exist without navigation')
s('Compare.SameVersion Diff.ShowDiff', P, 'Commit window diff (side-by-side)', '⌘D not mapped')
s('CompareTwoFiles', P, 'sleepgo diff <a> <b>', 'no in-IDE action')
s('Diff.ApplyLeftSide Diff.ApplyRightSide Diff.FocusOppositePane Diff.NextChange Diff.PrevChange Diff.ShowSettingsPopup NextDiff PreviousDiff DirDiffMenu.SynchronizeDiff DirDiffMenu.SynchronizeDiff.All', N, '', 'diff viewer is read-only')

# Run / Debug
s('Run', Y, 'Command::Run (⌃R)')
s('Debug', Y, 'Command::Debug (⌃D)')
s('RunClass', Y, 'Command::RunContext (⌃⇧R)')
s('DebugClass', Y, 'Command::DebugContext (⌃⇧D)')
s('ChooseRunConfiguration', Y, 'Command::ChooseRunConfiguration (⌃⌥R)')
s('ChooseDebugConfiguration', N)
s('Rerun', P, 'Run window rerun button', '⌘R is Replace in the editor (as in GoLand) — Run window key not mapped')
s('RerunTests', P, 'Run window "rerun failed"', '⌃⌘R not mapped')
s('Stop', Y, 'Command::Stop (⌘F2)')
s('StopBackgroundProcesses', N)
s('ToggleLineBreakpoint', Y, 'Command::ToggleBreakpoint (⌘F8)')
s('ToggleTemporaryLineBreakpoint EditBreakpoint ViewBreakpoints', N, '', 'no conditional/temporary breakpoints or breakpoint dialog')
s('StepOver', Y, 'Command::StepOver (F8)')
s('StepInto', Y, 'Command::StepInto (F7)')
s('StepOut', Y, 'Command::StepOut (⇧F8)')
s('Resume', Y, 'Command::Resume (⌘⌥R/F9)')
s('SmartStepInto ForceStepInto ForceStepOver RunToCursor ForceRunToCursor ShowExecutionPoint', N)
s('EvaluateExpression QuickEvaluateExpression XDebugger.NewWatch XDebugger.SetValue XDebugger.JumpToTypeSource XDebugger.AttachToProcess', N)
s('SwitchCoverage', N, '', 'no coverage')
s('CodeInspection.OnEditor RunInspection PopupHector', P, 'gopls + staticcheck diagnostics, Problems window', 'no Inspect Code action/profile')
s('SendEOF', P, 'terminal ⌃D goes to the shell', '⌘D in consoles not mapped')

# Tool windows & window management
s('ActivateProjectToolWindow ActivateBookmarksToolWindow ActivateRunToolWindow ActivateDebugToolWindow ActivateProblemsViewToolWindow ActivateStructureToolWindow ActivateVersionControlToolWindow ActivateCommitToolWindow', Y, 'Command::Activate(..) (⌘1…⌘0)')
s('ActivateFindToolWindow', Y, 'Command::Activate(Find) (⌘3)')
s('ActivateServicesToolWindow', P, '⌘8 → Docker (Services)', 'Services window lists Docker only')
s('ActivateTerminalToolWindow', Y, 'Command::Activate(Terminal) (⌥F12)')
s('ActivateUnitTestsToolWindow', P, 'Run window test tree', '⌘⌥8 not mapped')
s('HideAllWindows', Y, 'Command::HideAllToolWindows')
s('HideActiveWindow JumpToLastWindow MaximizeToolWindow ResizeToolWindowLeft ResizeToolWindowRight ResizeToolWindowUp ResizeToolWindowDown RestoreDefaultLayout ShowContent', N)
s('FocusEditor', P, 'Esc in tool windows', 'not a global action')
s('NextWindow PreviousWindow', Y, 'Command::NextProjectWindow/PreviousProjectWindow (⌘`)')
s('NextProjectWindow PreviousProjectWindow', Y, 'Command::NextProjectWindow/PreviousProjectWindow')
s('MinimizeCurrentWindow', Y, 'Command::MinimizeWindow (⌘M)')
s('ToggleFullScreen', Y, 'Command::ToggleFullScreen (⌃⌘F)')
s('ZoomCurrentWindow', N)
s('ZoomInIdeAction ZoomOutIdeAction ResetIdeScaleAction', Y, 'Command::ZoomInIde/ZoomOutIde/ResetIdeZoom')
s('Exit', Y, 'native menu Quit (⌘Q)')

# Project tree / files
s('SaveAll', Y, 'Command::SaveAll (⌘S)')
s('Synchronize Refresh ForceRefresh', P, 'Project window Refresh button; file watcher reloads clean tabs and the tree, File Cache Conflict for edited tabs; sync on window activation', '⌘⌥Y not mapped')
s('NewElementSamePlace', N)
s('NewScratchFile', Y, 'Command::NewScratchFile (⌘⇧N)')
s('CollapseTreeNode ExpandTreeNode FullyExpandTreeNode', N, '', 'tree has no keyboard navigation')
s('CollapseExpandableComponent ExpandExpandableComponent', N)
s('ExportToTextFile', N)

# Settings
s('ShowSettings', Y, 'Command::Settings (⌘,)')
s('ShowProjectStructureSettings', P, 'Settings › Go (GOROOT/GOPATH/Modules)', '⌘; not mapped')
s('QuickChangeScheme', P, 'Command::SwitchTheme (⌃`)', 'toggles dark/light instead of a scheme/keymap/view popup')
s('ContextHelp', N)
s('ServiceView.GroupByContributor ServiceView.ShowServices', N)
s('TodoViewGroupByFlattenPackage TodoViewGroupByShowModules TodoViewGroupByShowPackages', N, '', 'TODO window has no grouping')

AREAS = OrderedDict([
    ('Editor', lambda i: i.startswith(('Editor', '$', 'Comment', 'MoveLine', 'MoveStatement', 'Collapse', 'Expand', 'Select', 'Unselect', 'Hippie', 'Paste', 'AutoIndent', 'BraceOrQuote', 'Code', 'Emoji', 'Toggle Rendered', 'MoveElement', 'NextTemplate', 'PreviousTemplate', 'InsertLive', 'Surround', 'Unwrap', 'GotoCustomRegion', 'ExpandLiveTemplate', 'NextParameter', 'PrevParameter', 'ClassNameCompletion', 'SmartTypeCompletion', 'Dump', 'ToggleRendered', 'Console', 'List-', 'CloseGotIt', 'FileChooser', 'DuplicatesForm'))),
    ('Code assistance', lambda i: i in ('ParameterInfo', 'QuickJavaDoc', 'ExternalJavaDoc', 'ExpressionTypeInfo', 'QuickImplementations', 'ShowErrorDescription', 'ShowIntentionActions', 'QuickActionPopup', 'Generate', 'ReformatCode', 'ShowReformatFileDialog', 'OptimizeImports', 'ImplementMethods', 'OverrideMethods', 'CodeInspection.OnEditor', 'RunInspection', 'PopupHector', 'ToggleRenderedDocPresentation', 'SwitchHeaderSource')),
    ('Navigation', lambda i: i.startswith(('Goto', 'Back', 'Forward', 'Recent', 'Switcher', 'NextTab', 'PreviousTab', 'NextEditorTab', 'PreviousEditorTab', 'CloseContent', 'CloseActiveTab', 'NextSplitter', 'PrevSplitter', 'OpenInRightSplit', 'SplitChooser', 'EditSource', 'ViewSource', 'ShowNavBar', 'Method', 'JumpToLastChange', 'FileStructure', 'ShowBookmarks', 'ToggleBookmark', 'ShowTypeBookmarks', 'CallHierarchy', 'TypeHierarchy', 'SelectIn', 'ShowFilePath', 'CopyReference', 'CopyPaths'))),
    ('Search', lambda i: i.startswith(('Find', 'Replace', 'ShowSearchHistory', 'ToggleFindInSelection', 'TextSearch', 'ShowUsages', 'HighlightUsages', 'ShowSettingsAndFindUsages', 'NextOccurence', 'PreviousOccurence', 'Usage', 'SearchEverywhere', 'ShowFilterPopup'))),
    ('Refactor', lambda i: i == 'Move' or i.startswith(('Rename', 'Extract', 'Introduce', 'Inline', 'ChangeSignature', 'ChangeTypeSignature', 'SafeDelete', 'CopyElement', 'Refactorings', 'SelectVirtualTemplate'))),
    ('VCS / Git', lambda i: i.startswith(('Vcs', 'Git', 'ChangesView', 'Shelve', 'Compare', 'Diff', 'NextDiff', 'PreviousDiff', 'DirDiff', 'CompareTwoFiles'))),
    ('Run / Debug', lambda i: i.startswith(('Run', 'Debug', 'Choose', 'Rerun', 'Stop', 'ToggleLineBreakpoint', 'ToggleTemporaryLineBreakpoint', 'EditBreakpoint', 'ViewBreakpoints', 'Step', 'SmartStep', 'Force', 'Resume', 'Evaluate', 'QuickEvaluate', 'XDebugger', 'ShowExecutionPoint', 'SwitchCoverage', 'Compile'))),
    ('Terminal', lambda i: i in ('ActivateTerminalToolWindow', 'SendEOF')),
    ('Tool Windows & Window', lambda i: i.startswith(('Activate', 'Hide', 'JumpToLastWindow', 'MaximizeToolWindow', 'Resize', 'RestoreDefaultLayout', 'ShowContent', 'FocusEditor', 'NextWindow', 'PreviousWindow', 'NextProjectWindow', 'PreviousProjectWindow', 'Minimize', 'ToggleFullScreen', 'Zoom', 'ResetIde', 'Exit', 'ServiceView'))),
    ('Project Tree & Files', lambda i: i.startswith(('SaveAll', 'Synchronize', 'Refresh', 'ForceRefresh', 'NewElement', 'NewScratch', 'CollapseTreeNode', 'ExpandTreeNode', 'FullyExpandTreeNode', 'ExportToTextFile', 'TodoView'))),
    ('Settings', lambda i: i.startswith(('ShowSettings', 'ShowProjectStructure', 'QuickChangeScheme', 'ContextHelp'))),
])
def area_of(i):
    for name, f in [(n, f) for n, f in AREAS.items() if n not in ('Editor',)] + [('Editor', AREAS['Editor'])]:
        if f(i): return name
    return 'Other'

# Community vs proprietary: which jar defines the action.
COMMUNITY_PLUGINS = {'vcs-git', 'vcs-github', 'vcs-gitlab', 'markdown', 'terminal', 'yaml', 'json', 'sh', 'toml', 'properties', 'editorconfig',
                     'textmate', 'tasks', 'grazie', 'copyright', 'featuresTrainer', 'settingsSync', 'platform-images', 'gradle', 'maven',
                     'eclipse', 'java-i18n', 'devkit', 'performanceTesting', 'platform-bookmarks-plugin',
                     'platform-structureView-plugin', 'platform-todo-plugin', 'platform-vcs-split-plugin', 'vcs-hg', 'vcs-svn', 'vcs-perforce',
                     'xpath', 'remote-servers-git', 'makefile', 'searchEverywhereMl', 'mermaid', 'indexing-shared', 'dev'}
def origin(i):
    a = acts.get(i)
    if not a: return 'IntelliJ Platform keymap (intellij-community, Apache 2.0)'
    jar, cls = a['jar'], a['class']
    if jar.startswith('lib/'):
        return f'intellij-community (Apache 2.0): `{cls}`' if cls else 'intellij-community (Apache 2.0)'
    plugin = jar.split('/')[1]
    if plugin in COMMUNITY_PLUGINS:
        return f'intellij-community plugin `{plugin}` (Apache 2.0): `{cls}`' if cls else f'intellij-community plugin `{plugin}` (Apache 2.0)'
    return f'proprietary (JetBrains plugin `{plugin}`)'

def pretty(k):
    k = k.replace('meta', '⌘').replace('control', '⌃').replace('ctrl', '⌃').replace('alt', '⌥').replace('shift', '⇧')
    rep = {'BACK_SPACE': '⌫', 'DELETE': '⌦', 'ENTER': '↩', 'ESCAPE': 'Esc', 'TAB': 'Tab', 'UP': '↑', 'DOWN': '↓', 'LEFT': '←', 'RIGHT': '→',
           'OPEN_BRACKET': '[', 'CLOSE_BRACKET': ']', 'BACK_QUOTE': '`', 'SLASH': '/', 'DIVIDE': '÷', 'COMMA': ',', 'PERIOD': '.', 'MINUS': '-',
           'SUBTRACT': 'NumPad-', 'ADD': 'NumPad+', 'EQUALS': '=', 'MULTIPLY': 'NumPad*', 'PAGE_UP': 'PgUp', 'PAGE_DOWN': 'PgDn', 'SPACE': 'Space',
           'HOME': 'Home', 'END': 'End', 'INSERT': 'Insert', 'QUOTE': "'", 'SEMICOLON': ';'}
    out = []
    for part in k.split(', '):
        toks = part.split(' ')
        out.append(''.join(rep[t.upper()] if t.upper() in rep else t if len(t) <= 2 or t in '⌘⌃⌥⇧' else t.capitalize() if not t.startswith('F') else t for t in toks))
    return ', '.join(out)

rows = []
for i, keys in sorted(eff.items()):
    st, impl, note = S.get(i, (N, '', ''))
    if st == Y and impl.startswith('Command::'):
        # Verify the shortcut against SleepGo's keymap.
        parts = impl.split()[0].split('::')[1].split('(')[0].split('/')
        name = parts[0]
        names = {name}
        for part in parts[1:]:
            if ('Command::' + part) in cmds_src:
                names.add(part)
            else:
                # "MoveLineUp/Down" → MoveLineDown.
                words = re.findall(r'[A-Z][a-z]*', name)
                names.add(name[: len(name) - len(words[-1])] + part)
        mine = set().union(*[v for k, v in sleep_keys.items() if k.split('(')[0] in names]) if any(k.split('(')[0] in names for k in sleep_keys) else set()
        want = {goland_norm(k) for k in keys if goland_norm(k)}
        if mine and not (mine & want) and not (want & EDITOR_KEYS):
            st, note = P, (note + '; ' if note else '') + 'shortcut differs from GoLand'
        if not ('Command::' + name) in cmds_src and name not in cmds_src:
            print('unknown command', name, file=sys.stderr)
    rows.append((area_of(i), i, texts.get(i) or acts.get(i, {}).get('text') or i, ' / '.join(pretty(k) for k in keys), st, impl, note, origin(i)))

def table(rows):
    out = ['| Action | Shortcut (macOS) | Status | SleepGo | Missing / notes | Source |', '|---|---|---|---|---|---|']
    for _, i, t, k, st, impl, note, org in rows:
        out.append(f'| {t} (`{i}`) | {k} | {st} | {impl} | {note} | {org} |')
    return '\n'.join(out)

lines = ['# FEATURES — SleepGo vs GoLand', '',
         'Generated from GoLand 2025.x as installed in `~/Applications/GoLand.app` (data only: keymaps `$default.xml` +',
         '`Mac OS X 10.5+.xml`, action descriptors `*.xml`, `ActionsBundle.properties` and plugin bundles, extracted with the',
         'REA tools / `unzip`; no class files were decompiled). Statuses come from reading SleepGo\'s code (`src/`), and',
         'shortcuts are checked automatically against `src/commands.rs`.', '',
         'Legend: ✅ done · 🟡 partial (what is missing is noted) · ❌ missing · n/a not relevant to a Go IDE on macOS.',
         '"Source" tells whether GoLand\'s implementation lives in **JetBrains/intellij-community** (Apache 2.0, class name given)',
         'or in a **proprietary** JetBrains plugin.', '']
summary = Counter()
by_area = OrderedDict()
for r in rows:
    by_area.setdefault(r[0], []).append(r)
order = ['Editor', 'Code assistance', 'Navigation', 'Search', 'Refactor', 'VCS / Git', 'Run / Debug', 'Terminal', 'Tool Windows & Window', 'Project Tree & Files', 'Settings', 'Other']
lines.append('## Summary (macOS keymap actions)')
lines.append('')
lines.append('| Area | ✅ | 🟡 | ❌ | n/a |')
lines.append('|---|---|---|---|---|')
tot = Counter()
for a in order:
    c = Counter(r[4] for r in by_area.get(a, []))
    tot.update(c)
    if by_area.get(a): lines.append(f'| {a} | {c[Y]} | {c[P]} | {c[N]} | {c[X]} |')
lines.append(f'| **Total** | **{tot[Y]}** | **{tot[P]}** | **{tot[N]}** | **{tot[X]}** |')
lines.append('')
for a in order:
    if not by_area.get(a): continue
    lines.append(f'## {a}')
    lines.append('')
    lines.append(table(by_area[a]))
    lines.append('')

# Go plugin actions (proprietary go-plugin).
GO = {
 'Go.NewGoFile': (Y, 'Command::NewGoFile'), 'GoFmtProjectAction': (Y, 'Command::GoFmtProject'), 'GoFmtFileAction': (P, 'Reformat (gopls) per file', 'no explicit go fmt file action'),
 'GoImportsFileAction': (P, 'Optimize Imports (gopls)', 'no goimports action'), 'GoVetFileAction': (P, 'Command::GoVet', 'vets ./..., not the file'),
 'GoGenerateFileAction': (P, 'Command::GoGenerate', 'runs ./..., not the file'), 'GoGenerateConstructorAction': (Y, 'intentions.rs via ⌘N'),
 'GoGenerateGetterAction': (Y, 'intentions.rs'), 'GoGenerateSetterAction': (Y, 'intentions.rs'), 'GoGenerateGetterSetterAction': (Y, 'intentions.rs'),
 'GoGenerateMethodAction': (N, ''), 'GoGenerateStructFieldsFromJsonAction': (N, ''), 'GoGenerateTypeFromJsonAction': (N, ''),
 'GoAddMethodToInterfaceAction': (N, ''), 'GoIntroduceTypeAction': (N, ''), 'GoOpenSettings': (Y, 'Command::SetupGoroot / Settings › Go'),
 'com.goide.vgo.actions.VgoTidyAction': (Y, 'Command::GoModTidy'), 'com.goide.vgo.actions.VgoSyncAction': (P, 'go mod download on open', 'no manual Sync action'),
 'com.goide.vgo.actions.VgoVendorAction': (N, ''), 'Vgo.NewGoModFile': (N, ''), 'Vgo.NewGoWorkFile': (N, ''),
 'ImportPprofProfileAction': (N, '', 'profiler runs pprof but cannot import a profile'), 'GoEscapeAnalysisAction': (N, ''), 'GoCoreDumpAction': (N, ''),
 'GoReplayTraceAction': (N, ''), 'GoOpenInPlaygroundAction': (N, ''), 'GoShareInPlaygroundAction': (N, ''), 'DlvDumpAction': (N, '', 'no goroutine view'),
 'DlvFilterGoroutinesAction': (N, ''), 'DlvResetHiddenGoroutinesAction': (N, ''), 'DlvRewindAction': (N, ''), 'DlvToggleThreadsAction': (N, ''),
 'DlvShowTypesToggleAction': (N, ''), 'DlvShowPointerAddressesToggleAction': (N, ''), 'DlvShowUnreadableVariablesAction': (N, ''),
 'DlvEnableStringViewAction': (N, ''), 'ActivateGoOptimizationToolWindow': (N, ''), 'GoCallHierarchyPopupMenu.BaseOnThisDeclaration': (N, ''),
 'GoAddContentRootFromGopath': (N, ''), 'GoOpenProjectFromGopath': (P, 'Open folder', ''), 'GoRemoveContentRootAction': (N, ''),
 'GoSyntaxUpdateAction': (X, '', 'GoLand internal'), 'GoToggleCachingAction': (X, '', 'GoLand internal'),
}
lines.append('## Go plugin actions (proprietary `go-plugin`, no shortcut)')
lines.append('')
lines.append('| Action | Status | SleepGo | Notes |')
lines.append('|---|---|---|---|')
gc = Counter()
for i, v in sorted(GO.items(), key=lambda kv: texts.get(kv[0], kv[0])):
    st, impl = v[0], v[1]
    note = v[2] if len(v) > 2 else ''
    gc[st] += 1
    lines.append(f'| {texts.get(i) or acts.get(i, {}).get("text") or i} (`{i}`) | {st} | {impl} | {note} |')
lines.append('')
lines.append(f'Go plugin: ✅ {gc[Y]} · 🟡 {gc[P]} · ❌ {gc[N]} · n/a {gc[X]}')
lines.append('')

# Tool windows.
TW = OrderedDict([
 ('Project', (Y, 'Project tree with sizes/times, git colors')), ('Commit', (P, 'Commit window', 'no changelists, amend, message history')),
 ('Structure', (Y, 'gopls documentSymbol')), ('Bookmarks', (Y, '')), ('Run', (Y, 'go run + test tree')), ('Debug', (P, 'frames, variables', 'no watches, evaluate, goroutines')),
 ('Problems View', (Y, 'gopls/staticcheck diagnostics')), ('Terminal', (Y, 'PTY + vt100; session tabs (Local, Local (2)…, ⌘T/⌘W, rename, closes when the shell ends), Find (⌘F, ↩/⇧↩, ⌘G), selection/copy, ⌘K Clear Buffer, ⌘A Select All, pixel-smooth scroll, wheel in less/vim, Option as Meta, blinking cursor (Settings › Tools › Terminal). Missing: split, move to editor, command completion, hyperlinks, type-ahead')), ('Version Control', (P, 'Git log', 'no branches tree/filters')),
 ('Find', (P, 'usages/results list', 'no grouping, preview or filters')), ('TODO', (P, 'TODO/FIXME list', 'no grouping')),
 ('Services', (P, 'Docker panel', 'Docker only; Kubernetes separate')), ('Database', (P, 'SQLite/PostgreSQL/MySQL via CLIs', 'no schema tree/editor')),
 ('Coverage', (N, '')), ('Notifications', (N, '')), ('AIAssistant', (P, 'AI Chat (Claude Code CLI)', 'different provider')),
 ('Go Optimization', (N, '')), ('Endpoints', (N, '')), ('Pull Requests', (N, '')), ('Merge Requests', (N, '')), ('make', (N, '', 'Makefile targets can only be run from the terminal')),
 ('Learn', (X, '')), ('Backup and Sync History', (X, '')), ('TypeScript', (X, '')), ('Remote Host', (N, '')), ('File Transfer', (N, '')),
 ('Database Changes', (N, '')), ('Statistics Event Log', (X, '')), ('EventQueue Watcher', (X, '')), ('UI Theme Color Picker', (X, '')),
 ('Commit_Guest', (X, '')),
])
lines.append('## Tool windows')
lines.append('')
lines.append('| Tool window | Status | SleepGo | Notes | Source |')
lines.append('|---|---|---|---|---|')
for name, v in TW.items():
    info = tws.get(name)
    if info:
        plugin = info['jar'].split('/')[1] if info['jar'].startswith('plugins') else 'platform'
        src = f"intellij-community (Apache 2.0): `{info['factory']}`" if plugin == 'platform' or plugin in COMMUNITY_PLUGINS else f'proprietary (`{plugin}`)'
    else:
        src = 'registered in code (intellij-community)'
    lines.append(f'| {name} | {v[0]} | {v[1]} | {v[2] if len(v) > 2 else ""} | {src} |')
lines.append('')
lines.append('SleepGo extras with no GoLand tool window: Kubernetes, HTTP Client (GoLand: editor-based), Profiler (pprof), Package Diagram, Local History.')
lines.append('')
lines.append(f'_GoLand has {len(acts)} action descriptors in total; the {len(eff)} with a macOS shortcut are rated above, plus the Go plugin actions and tool windows. Most other actions belong to Java, JavaScript, database, Docker and other non-Go plugins._')
open(os.path.expanduser('~/Projects/sleepgo/FEATURES.md'), 'w').write('\n'.join(lines) + '\n')
json.dump({'areas': {a: dict(Counter(r[4] for r in by_area.get(a, []))) for a in order}, 'go': dict(gc)}, open('summary.json', 'w'), indent=1)
print(json.dumps({a: dict(Counter(r[4] for r in by_area.get(a, []))) for a in order}, ensure_ascii=False))
print('go', dict(gc))
unrated = [i for i in eff if i not in S]
print('unrated (defaulted to ❌):', unrated)
