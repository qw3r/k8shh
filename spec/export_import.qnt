// Formal state-machine specification of k8shh TUI export/import
// (openspec/changes/tui-secret-export-import/).
//
// Models:
//   - Minimal CLI surface: -v/--version, -h/--help, --mock, bare non-TTY guard,
//     and rejection of removed headless export/import subcommands (no YAML)
//   - Keybindings via k9s-style `:` Action Menu in Browse mode:
//     - `:` opens `ActionMenuRoot`
//     - `f` in `ActionMenuRoot` enters `ActionMenuFile`
//     - `e` in `ActionMenuFile` opens `ExportModal` (`: f e`)
//     - `i` in `ActionMenuFile` opens `ImportModal` (`: f i`)
//     - `Bksp` in `ActionMenuFile` returns to `ActionMenuRoot`; `Esc` (or `Bksp` in root) returns to `Browse`
//     - Avoids `Ctrl+E` end-of-line, `Ctrl+I`/`Tab` (`0x09`), macOS dead keys `⌥e`/`⌥i`, and bare ANSI CSI split traps `B`/`H`/`[`
//     - `Tab` remains `toggleFocusZone` (never hijacked for Import)
//   - Export modal (`: f e` in Browse, Toolbar or List):
//     - Exports current draft `entries` (including unsaved edits)
//     - Format: `FmtJson` (default, lossless text+binary) or `FmtDotenv` (skips binary with notice)
//     - Filename prompt with validation (blank path, directory path, blank/duplicate keys)
//     - Overwrite confirmation when target file already exists (`y`/`Enter` overwrites, `n`/`Esc` cancels)
//     - Live non-blocking git-ignore warning when inside a git repo and target is unignored
//     - Never modifies cluster, draft entries, original baseline, or undo/redo stacks
//   - Import modal (`: f i` in Browse, Toolbar or List):
//     - Filename prompt with directory autocomplete dropdown (filter, Up/Down, Tab complete, Enter descend)
//       covering directories, `.json`, and `.env` / `.env.*` files
//     - Format detection (`.json` vs `.env` / `.env.*`)
//     - Strict validation for both JSON and POSIX `.env` (single-quoted) formats:
//       missing/unsupported format (e.g. YAML)/invalid JSON/invalid Base64/non-string/blank/duplicate key,
//       plus `.env` missing `=`, `export ` prefix, unclosed single quote, trailing chars, invalid escape, malformed line
//     - Merge-into-draft semantics: updates matching keys (preserving id/originalKey), adds new keys,
//       preserves absent keys untouched (including binary keys on `.env` import), sorts keys deterministically
//     - Single undo snapshot pushed ONLY when merge actually changes entries (no-op pushes none)
//     - Exact round-trip no-op for both JSON and `.env` exports imported back into the same secret
//     - Zero cluster writes during import or export; changes persist only via ConfirmSave
//
// Run:
//   mise x npm:@informalsystems/quint@0.35.0 -- quint typecheck spec/export_import.qnt
//   mise x npm:@informalsystems/quint@0.35.0 -- quint run spec/export_import.qnt --invariant=allInvariants --max-samples=2000 --max-steps=20

module export_import {
  // ── Domain constants ──────────────────────────────────────────────────────
  val ALL_KEYS_SORTED: List[str] = List(
    "API_KEY",
    "DB_URL",
    "FEATURE_FLAG",
    "NEW_KEY",
    "TLS_RAW_KEY"
  )

  // Finite set of paths modeling blank, directory, existing, gitignored, and unignored targets.
  val EXPORT_PATHS: Set[str] = Set(
    "",
    "dir/",
    "secret.json",
    "secret.env",
    "existing.json",
    "existing.env",
    "repo/ignored.json",
    "repo/unignored.json",
    "repo/unignored.env"
  )

  // Filesystem entries for import autocomplete modeling directories and files (including dotfiles).
  val FS_DIRS: Set[str] = Set("exports/", "repo/")
  val FS_JSON_FILES: Set[str] = Set(
    "secret.json",
    "exports/patch.json",
    "exports/empty.json",
    "repo/unignored.json",
    ".hidden.json"
  )
  val FS_DOTENV_FILES: Set[str] = Set(
    "secret.env",
    "exports/patch.env",
    ".env.local"
  )
  val FS_UNSUPPORTED_FILES: Set[str] = Set(
    "secret.yaml"
  )

  val MAX_VISIBLE_SUGGESTIONS: int = 6

  // ── Types ─────────────────────────────────────────────────────────────────
  type EntryId = int

  type EntryValue = {
    value: str,
    binary: bool
  }

  type SecretMap = str -> EntryValue

  type Entry = {
    id: EntryId,
    key: str,
    value: str,
    originalKey: str, // "" represents None (newly added entry)
    binary: bool
  }

  // Supported export formats: JSON (default) and .env (shell). No YAML.
  type ExportFormat = FmtJson | FmtDotenv

  type CliCmd =
    | CliNone
    | CliBare
    | CliVersion
    | CliHelp
    | CliUnknownSubcommand // e.g. removed `export` or `import`

  type CliPhase = CliIdle | CliOk | CliError | CliRunningTui

  type FocusZone = ToolbarZone | EntriesList

  type LastKey =
    | KeyNone
    | KeyTab
    | KeyColon
    | KeyMenuF
    | KeyMenuE
    | KeyMenuI
    | KeyCtrlE
    | KeyCtrlI
    | KeyBareB
    | KeyBareH
    | KeyBareLBracket

  type Mode =
    | Browse
    | ActionMenuRoot
    | ActionMenuFile
    | ExportModal
    | ExportConfirmOverwrite
    | ImportModal
    | ConfirmSave

  type ExportError =
    | ExpNoError
    | ExpBlankPath
    | ExpIsDirectory
    | ExpInvalidKeys

  type ImportError =
    | ImpNoError
    | ImpMissingFile
    | ImpUnsupportedFormat
    | ImpInvalidJson
    | ImpInvalidBase64
    | ImpNonStringScalar
    | ImpBlankKey
    | ImpDuplicateTrimmedKey
    | ImpDotenvMissingEquals
    | ImpDotenvExportPrefix
    | ImpDotenvUnclosedQuote
    | ImpDotenvTrailingChars
    | ImpDotenvInvalidEscape
    | ImpDotenvMalformedLine

  type StoredFile = {
    format: ExportFormat,
    data: SecretMap,
    skippedBinary: int
  }

  type GitStatus = GitNotInRepo | GitIgnored | GitNotIgnored

  type LastStepKind =
    | StepNone
    | StepCli
    | StepUi
    | StepDraftEdit
    | StepExportWrite
    | StepExportConfirmOverwrite
    | StepImportMerge
    | StepImportNoOp
    | StepImportError
    | StepUndo
    | StepRedo
    | StepSave

  // ── State variables ───────────────────────────────────────────────────────
  // CLI lifecycle
  var cliCmd: CliCmd
  var cliPhase: CliPhase
  var stdoutHasTty: bool
  var mockFlag: bool

  // TUI core state
  var hasSecret: bool
  var clusterSecret: SecretMap
  var original: SecretMap
  var entries: List[Entry]
  var nextId: EntryId
  var undoStack: List[List[Entry]]
  var redoStack: List[List[Entry]]
  var filterActive: bool
  var focusZone: FocusZone
  var keyboardEnhanced: bool // DISAMBIGUATE_ESCAPE_CODES enabled (Kitty keyboard protocol)
  var lastKey: LastKey
  var focusZoneBefore: FocusZone
  var selectedIndex: int
  var mode: Mode
  var statusMsg: str

  // Virtual filesystem
  var files: str -> StoredFile

  // Export modal state
  var exportFormat: ExportFormat
  var exportPath: str
  var exportError: ExportError
  var gitWarning: bool
  var exportDotenvBinaryNotice: bool
  var exportSkippedCount: int
  var lastExportedPath: str
  var lastExportedFormat: ExportFormat
  var lastExportedSourceEntries: List[Entry]
  var lastExportWriteWasOverwrite: bool
  var lastExportTargetExistedBefore: bool

  // Import modal state
  var importPath: str
  var importError: ImportError
  var acSuggestions: List[str]
  var acHighlight: int
  var lastImportedMap: SecretMap
  var lastImportFormat: ExportFormat
  var lastImportWasJsonRoundTrip: bool
  var lastImportWasDotenvRoundTrip: bool
  var preImportEntries: List[Entry]
  var undoPushedByImport: bool
  var lastStepWasUndoAfterImport: bool

  // Ghost variables for transition invariants
  var lastStepKind: LastStepKind
  var entriesBefore: List[Entry]
  var originalBefore: SecretMap
  var undoStackBefore: List[List[Entry]]
  var redoStackBefore: List[List[Entry]]
  var clusterSecretBefore: SecretMap

  // ── Pure helpers ──────────────────────────────────────────────────────────
  pure def listToSet(es: List[Entry]): Set[Entry] =
    es.foldl(Set(), (acc, e) => acc.union(Set(e)))

  pure def entryIds(es: List[Entry]): Set[EntryId] =
    listToSet(es).map(e => e.id)

  pure def entryKeys(es: List[Entry]): Set[str] =
    listToSet(es).map(e => e.key)

  pure def entriesToMap(es: List[Entry]): SecretMap =
    listToSet(es).map(e => e.key).mapBy(k =>
      es.foldl({ value: "", binary: false }, (acc, e) =>
        if (e.key == k) { value: e.value, binary: e.binary } else acc
      )
    )

  pure def textOnlyMap(m: SecretMap): SecretMap = {
    val textKeys = m.keys().filter(k => not(m.get(k).binary))
    textKeys.mapBy(k => m.get(k))
  }

  pure def binaryKeyCount(m: SecretMap): int =
    m.keys().filter(k => m.get(k).binary).size()

  pure def hasBlankKeys(es: List[Entry]): bool =
    listToSet(es).exists(e => e.key == "")

  pure def hasDuplicateKeys(es: List[Entry]): bool =
    val nonBlank = listToSet(es).filter(e => e.key != "")
    nonBlank.map(e => e.key).size() < nonBlank.size()

  pure def isDirty(orig: SecretMap, cur: List[Entry]): bool =
    entriesToMap(cur) != orig

  pure def clampIndex(idx: int, len: int): int =
    if (len <= 0) 0
    else if (idx < 0) 0
    else if (idx >= len) len - 1
    else idx

  pure def keyOrder(k: str): int =
    if (k == "API_KEY") 0
    else if (k == "DB_URL") 1
    else if (k == "FEATURE_FLAG") 2
    else if (k == "NEW_KEY") 3
    else if (k == "TLS_RAW_KEY") 4
    else 99

  pure def isSortedByKey(es: List[Entry]): bool =
    if (es.length() <= 1) true
    else 0.to(es.length() - 2).forall(i => keyOrder(es[i].key) < keyOrder(es[i + 1].key))

  pure def gitStatusForPath(p: str): GitStatus =
    if (p == "repo/ignored.json") GitIgnored
    else if (p == "repo/unignored.json" or p == "repo/unignored.env") GitNotIgnored
    else GitNotInRepo

  pure def isGitWarningPath(p: str): bool =
    gitStatusForPath(p) == GitNotIgnored

  pure def isDirPath(p: str): bool =
    p == "dir/" or FS_DIRS.contains(p)

  pure def defaultPathForFormat(fmt: ExportFormat): str =
    if (fmt == FmtJson) "secret.json" else "secret.env"

  pure def switchFormatExt(p: str, fmt: ExportFormat): str =
    if (fmt == FmtJson) {
      if (p == "secret.env") "secret.json"
      else if (p == "existing.env") "existing.json"
      else if (p == "repo/unignored.env") "repo/unignored.json"
      else p
    } else {
      if (p == "secret.json") "secret.env"
      else if (p == "existing.json") "existing.env"
      else if (p == "repo/unignored.json") "repo/unignored.env"
      else p
    }

  pure def formatExportData(src: List[Entry], fmt: ExportFormat): StoredFile = {
    val fullMap = entriesToMap(src)
    if (fmt == FmtJson) {
      { format: FmtJson, data: fullMap, skippedBinary: 0 }
    } else {
      { format: FmtDotenv, data: textOnlyMap(fullMap), skippedBinary: binaryKeyCount(fullMap) }
    }
  }

  // Merge imported JSON map into existing draft entries:
  // - matching keys updated in place (preserving id & originalKey)
  // - new keys added with fresh ids (originalKey = key if in orig and unclaimed)
  // - absent keys preserved untouched
  // - sorted canonically by key
  pure def mergeEntries(
    cur: List[Entry],
    imported: SecretMap,
    orig: SecretMap,
    startNextId: EntryId
  ): { merged: List[Entry], nextId: EntryId, added: int, updated: int } = {
    val claimedOrig = listToSet(cur).filter(e => e.originalKey != "").map(e => e.originalKey)
    val curMap = cur.foldl(Map(), (acc, e) => acc.put(e.key, e))
    val allKeys = entryKeys(cur).union(imported.keys())
    val orderedKeys = ALL_KEYS_SORTED.foldl(List(), (acc, k) =>
      if (allKeys.contains(k)) acc.append(k) else acc
    )
    val initAcc = {
      merged: List(),
      nextId: startNextId,
      added: 0,
      updated: 0
    }
    orderedKeys.foldl(initAcc, (acc, k) =>
      if (curMap.keys().contains(k)) {
        val existing = curMap.get(k)
        if (imported.keys().contains(k)) {
          val impVal = imported.get(k)
          val updatedEntry = { ...existing, value: impVal.value, binary: impVal.binary }
          val didUpdate = (impVal.value != existing.value) or (impVal.binary != existing.binary)
          {
            merged: acc.merged.append(updatedEntry),
            nextId: acc.nextId,
            added: acc.added,
            updated: if (didUpdate) acc.updated + 1 else acc.updated
          }
        } else {
          // Absent from import: preserve untouched.
          {
            merged: acc.merged.append(existing),
            nextId: acc.nextId,
            added: acc.added,
            updated: acc.updated
          }
        }
      } else {
        val impVal = imported.get(k)
        val origKey = if (orig.keys().contains(k) and not(claimedOrig.contains(k))) k else ""
        val newEntry = {
          id: acc.nextId,
          key: k,
          value: impVal.value,
          originalKey: origKey,
          binary: impVal.binary
        }
        {
          merged: acc.merged.append(newEntry),
          nextId: acc.nextId + 1,
          added: acc.added + 1,
          updated: acc.updated
        }
      }
    )
  }

  // Format detection on import: `.json` => JSON; `.env` / `.env.*` => .env.
  pure def detectImportFormat(p: str): ExportFormat =
    if (FS_JSON_FILES.contains(p) or p == "existing.json" or p == "repo/ignored.json")
      FmtJson
    else
      FmtDotenv

  pure def isSupportedImportFile(p: str): bool =
    FS_JSON_FILES.contains(p) or FS_DOTENV_FILES.contains(p) or p == "existing.json"
    or p == "existing.env" or p == "repo/ignored.json" or p == "repo/unignored.env"

  // Computes capped (<= 6) autocomplete suggestions for a given input prefix.
  // Covers directories, `.json`, and `.env` / `.env.*` files (excluding dotfiles unless prefix starts with `.`).
  pure def suggestionsForPath(prefix: str): List[str] =
    if (prefix == "")
      List("exports/", "repo/", "secret.env", "secret.json")
    else if (prefix == ".")
      List(".env.local", ".hidden.json")
    else if (prefix == "exports/")
      List("exports/empty.json", "exports/patch.env", "exports/patch.json")
    else if (prefix == "repo/")
      List("repo/unignored.json")
    else if (prefix == "sec")
      List("secret.env", "secret.json")
    else if (prefix == "exp")
      List("exports/")
    else if (prefix == "rep")
      List("repo/")
    else
      List()

  pure val initialEntries: List[Entry] = List(
    { id: 1, key: "API_KEY", value: "v1", originalKey: "API_KEY", binary: false },
    { id: 2, key: "DB_URL", value: "https://example.com", originalKey: "DB_URL", binary: false },
    { id: 3, key: "TLS_RAW_KEY", value: "b64:AQID", originalKey: "TLS_RAW_KEY", binary: true }
  )

  pure val initialSecretMap: SecretMap = Map(
    "API_KEY" -> { value: "v1", binary: false },
    "DB_URL" -> { value: "https://example.com", binary: false },
    "TLS_RAW_KEY" -> { value: "b64:AQID", binary: true }
  )

  pure val initialFiles: str -> StoredFile = Map(
    "existing.json" -> {
      format: FmtJson,
      data: Map("API_KEY" -> { value: "old", binary: false }),
      skippedBinary: 0
    },
    "existing.env" -> {
      format: FmtDotenv,
      data: Map("API_KEY" -> { value: "old", binary: false }),
      skippedBinary: 0
    },
    "exports/patch.json" -> {
      format: FmtJson,
      data: Map(
        "API_KEY" -> { value: "v2", binary: false },
        "NEW_KEY" -> { value: "added", binary: false }
      ),
      skippedBinary: 0
    },
    "exports/patch.env" -> {
      format: FmtDotenv,
      data: Map(
        "API_KEY" -> { value: "v2_env", binary: false },
        "FEATURE_FLAG" -> { value: "true", binary: false }
      ),
      skippedBinary: 0
    },
    ".env.local" -> {
      format: FmtDotenv,
      data: Map(
        "DB_URL" -> { value: "https://local.example.com", binary: false }
      ),
      skippedBinary: 0
    },
    "exports/empty.json" -> {
      format: FmtJson,
      data: Map(),
      skippedBinary: 0
    }
  )

  // ── Init ──────────────────────────────────────────────────────────────────
  action init = all {
    cliCmd' = CliNone,
    cliPhase' = CliIdle,
    stdoutHasTty' = false,
    mockFlag' = false,
    hasSecret' = true,
    clusterSecret' = initialSecretMap,
    original' = initialSecretMap,
    entries' = initialEntries,
    nextId' = 4,
    undoStack' = List(),
    redoStack' = List(),
    filterActive' = false,
    focusZone' = EntriesList,
    keyboardEnhanced' = false,
    lastKey' = KeyNone,
    focusZoneBefore' = EntriesList,
    selectedIndex' = 0,
    mode' = Browse,
    statusMsg' = "",
    files' = initialFiles,
    exportFormat' = FmtJson,
    exportPath' = "",
    exportError' = ExpNoError,
    gitWarning' = false,
    exportDotenvBinaryNotice' = false,
    exportSkippedCount' = 0,
    lastExportedPath' = "",
    lastExportedFormat' = FmtJson,
    lastExportedSourceEntries' = List(),
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = "",
    importError' = ImpNoError,
    acSuggestions' = List(),
    acHighlight' = 0,
    lastImportedMap' = Map(),
    lastImportFormat' = FmtJson,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = List(),
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepNone,
    entriesBefore' = initialEntries,
    originalBefore' = initialSecretMap,
    undoStackBefore' = List(),
    redoStackBefore' = List(),
    clusterSecretBefore' = initialSecretMap
  }

  // Helper to snapshot ghost variables before a transition.
  // In Quint, actions assign primed variables directly.

  // ── CLI lifecycle actions ─────────────────────────────────────────────────

  // Bare `k8shh` without TTY fails cleanly with exit error.
  action cliBareNonTty = all {
    cliPhase == CliIdle,
    cliCmd' = CliBare,
    cliPhase' = CliError,
    stdoutHasTty' = false,
    mockFlag' = false,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    mode' = mode,
    statusMsg' = "k8shh requires an interactive terminal (TTY).",
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepCli,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // `--version` or `--help` succeed even without TTY.
  action cliVersionOrHelp = {
    nondet cmd = Set(CliVersion, CliHelp).oneOf()
    nondet tty = Set(true, false).oneOf()
    all {
      cliPhase == CliIdle,
      cliCmd' = cmd,
      cliPhase' = CliOk,
      stdoutHasTty' = tty,
      mockFlag' = false,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = mode,
      statusMsg' = "",
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepCli,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  // Removed headless `export` / `import` CLI subcommands are rejected.
  action cliRejectUnknownSubcommand = {
    nondet tty = Set(true, false).oneOf()
    all {
      cliPhase == CliIdle,
      cliCmd' = CliUnknownSubcommand,
      cliPhase' = CliError,
      stdoutHasTty' = tty,
      mockFlag' = false,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = mode,
      statusMsg' = "Unknown subcommand",
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepCli,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  // Launch interactive TUI (requires stdout TTY, optional --mock, may or may not have a secret loaded).
  action cliLaunchTui = {
    nondet useMock = Set(true, false).oneOf()
    nondet loaded = Set(true, false).oneOf()
    nondet zone = Set(ToolbarZone, EntriesList).oneOf()
    nondet enhanced = Set(true, false).oneOf()
    all {
      cliPhase == CliIdle,
      cliCmd' = CliBare,
      cliPhase' = CliRunningTui,
      stdoutHasTty' = true,
      mockFlag' = useMock,
      hasSecret' = loaded,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = zone,
      selectedIndex' = 0,
      mode' = Browse,
      statusMsg' = "",
      files' = files,
      exportFormat' = FmtJson,
      exportPath' = "",
      exportError' = ExpNoError,
      gitWarning' = false,
      exportDotenvBinaryNotice' = false,
      exportSkippedCount' = 0,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = "",
      importError' = ImpNoError,
      acSuggestions' = List(),
      acHighlight' = 0,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
      lastImportWasJsonRoundTrip' = false,
      lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepCli,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
      keyboardEnhanced' = enhanced,
      lastKey' = KeyNone,
      focusZoneBefore' = zone
    }
  }

  // ── Draft editing in Browse mode ──────────────────────────────────────────

  action toggleFocusZone = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    focusZone' = if (focusZone == ToolbarZone) EntriesList else ToolbarZone,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    selectedIndex' = selectedIndex,
    mode' = mode,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyTab,
    focusZoneBefore' = focusZone
  }

  action editDraftTextValue = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    hasSecret,
    entries.length() > 0,
    val newEntries = entries.foldl(List(), (acc, e) =>
      if (e.key == "API_KEY") acc.append({ ...e, value: "draft_edited" })
      else acc.append(e)
    )
    all {
      newEntries != entries,
      entries' = newEntries,
      undoStack' = undoStack.append(entries),
      redoStack' = List(),
      filterActive' = true,
      cliCmd' = cliCmd,
      cliPhase' = cliPhase,
      stdoutHasTty' = stdoutHasTty,
      mockFlag' = mockFlag,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      nextId' = nextId,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = mode,
      statusMsg' = statusMsg,
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepDraftEdit,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  // ── `:` Action Menu (`: f e` Export, `: f i` Import) ──────────────────────

  action openActionMenu = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    mode' = ActionMenuRoot,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyColon,
    focusZoneBefore' = focusZone
  }

  action actionMenuSelectFile = all {
    cliPhase == CliRunningTui,
    mode == ActionMenuRoot,
    mode' = ActionMenuFile,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyMenuF,
    focusZoneBefore' = focusZone
  }

  action actionMenuBack = all {
    cliPhase == CliRunningTui,
    mode == ActionMenuFile,
    mode' = ActionMenuRoot,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action actionMenuCancel = all {
    cliPhase == CliRunningTui,
    mode == ActionMenuRoot or mode == ActionMenuFile,
    mode' = Browse,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // ── Export modal (`: f e` in ActionMenuFile) ──────────────────────────────

  action openExportModal = all {
    cliPhase == CliRunningTui,
    mode == ActionMenuFile,
    if (not(hasSecret)) all {
      mode' = Browse,
      statusMsg' = "No secret loaded to export.",
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount
    } else {
      val defaultPath = defaultPathForFormat(FmtJson)
      all {
        mode' = ExportModal,
        exportFormat' = FmtJson,
        exportPath' = defaultPath,
        exportError' = ExpNoError,
        gitWarning' = isGitWarningPath(defaultPath),
        exportDotenvBinaryNotice' = false,
        exportSkippedCount' = 0,
        statusMsg' = ""
      }
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    files' = files,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyMenuE,
    focusZoneBefore' = focusZone
  }

  action exportToggleFormat = all {
    cliPhase == CliRunningTui,
    mode == ExportModal,
    val nextFmt = if (exportFormat == FmtJson) FmtDotenv else FmtJson
    val nextPath = switchFormatExt(exportPath, nextFmt)
    val binCount = binaryKeyCount(entriesToMap(entries))
    all {
      exportFormat' = nextFmt,
      exportPath' = nextPath,
      exportError' = ExpNoError,
      gitWarning' = isGitWarningPath(nextPath),
      exportDotenvBinaryNotice' = (nextFmt == FmtDotenv and binCount > 0),
      exportSkippedCount' = if (nextFmt == FmtDotenv) binCount else 0
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    mode' = ExportModal,
    statusMsg' = statusMsg,
    files' = files,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action exportSetPath = {
    nondet nextPath = EXPORT_PATHS.oneOf()
    all {
      cliPhase == CliRunningTui,
      mode == ExportModal,
      exportPath' = nextPath,
      exportError' = ExpNoError,
      gitWarning' = isGitWarningPath(nextPath),
      cliCmd' = cliCmd,
      cliPhase' = cliPhase,
      stdoutHasTty' = stdoutHasTty,
      mockFlag' = mockFlag,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = ExportModal,
      statusMsg' = statusMsg,
      files' = files,
      exportFormat' = exportFormat,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepUi,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  action exportSubmit = all {
    cliPhase == CliRunningTui,
    mode == ExportModal,
    if (exportPath == "") all {
      mode' = ExportModal,
      exportError' = ExpBlankPath,
      files' = files,
      statusMsg' = statusMsg,
      lastExportedPath' = lastExportedPath,
      lastExportedFormat' = lastExportedFormat,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      lastStepKind' = StepUi
    } else if (isDirPath(exportPath)) all {
      mode' = ExportModal,
      exportError' = ExpIsDirectory,
      files' = files,
      statusMsg' = statusMsg,
      lastExportedPath' = lastExportedPath,
      lastExportedFormat' = lastExportedFormat,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      lastStepKind' = StepUi
    } else if (hasBlankKeys(entries) or hasDuplicateKeys(entries)) all {
      mode' = ExportModal,
      exportError' = ExpInvalidKeys,
      files' = files,
      statusMsg' = statusMsg,
      lastExportedPath' = lastExportedPath,
      lastExportedFormat' = lastExportedFormat,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      lastStepKind' = StepUi
    } else if (files.keys().contains(exportPath)) all {
      // Existing file MUST ask for overwrite confirmation before writing.
      mode' = ExportConfirmOverwrite,
      exportError' = ExpNoError,
      files' = files,
      statusMsg' = statusMsg,
      lastExportedPath' = lastExportedPath,
      lastExportedFormat' = lastExportedFormat,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = true,
      lastStepKind' = StepUi
    } else {
      // New file: write directly (git warning is non-blocking).
      val outFile = formatExportData(entries, exportFormat)
      all {
        mode' = Browse,
        exportError' = ExpNoError,
        files' = files.put(exportPath, outFile),
        statusMsg' = "Exported",
        lastExportedPath' = exportPath,
        lastExportedFormat' = exportFormat,
        lastExportedSourceEntries' = entries,
        lastExportWriteWasOverwrite' = false,
        lastExportTargetExistedBefore' = false,
        lastStepKind' = StepExportWrite
      }
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action exportConfirmOverwrite = all {
    cliPhase == CliRunningTui,
    mode == ExportConfirmOverwrite,
    val outFile = formatExportData(entries, exportFormat)
    all {
      mode' = Browse,
      exportError' = ExpNoError,
      files' = files.put(exportPath, outFile),
      statusMsg' = "Exported (overwritten)",
      lastExportedPath' = exportPath,
      lastExportedFormat' = exportFormat,
      lastExportedSourceEntries' = entries,
      lastExportWriteWasOverwrite' = true,
      lastExportTargetExistedBefore' = files.keys().contains(exportPath),
      lastStepKind' = StepExportConfirmOverwrite
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action exportDeclineOverwrite = all {
    cliPhase == CliRunningTui,
    mode == ExportConfirmOverwrite,
    mode' = ExportModal,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action exportCancel = all {
    cliPhase == CliRunningTui,
    mode == ExportModal,
    mode' = Browse,
    exportError' = ExpNoError,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // ── Import modal (`: f i` in ActionMenuFile) ──────────────────────────────
  // Using `: f i` avoids `Ctrl+E` (end-of-line), `Ctrl+I`/`Tab` (0x09), macOS
  // Option dead keys (`⌥e`/`⌥i`), and bare ANSI CSI split traps (`B`/`H`/`[`).

  action openImportModal = all {
    cliPhase == CliRunningTui,
    mode == ActionMenuFile,
    if (not(hasSecret)) all {
      mode' = Browse,
      statusMsg' = "No secret loaded to import into.",
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight
    } else all {
      mode' = ImportModal,
      importPath' = "",
      importError' = ImpNoError,
      acSuggestions' = suggestionsForPath(""),
      acHighlight' = 0,
      statusMsg' = ""
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyMenuI,
    focusZoneBefore' = focusZone
  }

  action importTypePrefix = {
    nondet prefix = Set(
      "",
      ".",
      "sec",
      "exp",
      "rep",
      "exports/",
      "repo/",
      "exports/patch.json",
      "exports/patch.env",
      "exports/empty.json",
      ".env.local",
      "secret.json",
      "secret.env",
      "secret.yaml"
    ).oneOf()
    all {
      cliPhase == CliRunningTui,
      mode == ImportModal,
      importPath' = prefix,
      importError' = ImpNoError,
      acSuggestions' = suggestionsForPath(prefix),
      acHighlight' = 0,
      cliCmd' = cliCmd,
      cliPhase' = cliPhase,
      stdoutHasTty' = stdoutHasTty,
      mockFlag' = mockFlag,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = ImportModal,
      statusMsg' = statusMsg,
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepUi,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  action importAutocompleteMove = {
    nondet delta = Set(-1, 1).oneOf()
    all {
      cliPhase == CliRunningTui,
      mode == ImportModal,
      acSuggestions.length() > 0,
      acHighlight' = clampIndex(acHighlight + delta, acSuggestions.length()),
      cliCmd' = cliCmd,
      cliPhase' = cliPhase,
      stdoutHasTty' = stdoutHasTty,
      mockFlag' = mockFlag,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      mode' = ImportModal,
      statusMsg' = statusMsg,
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      importError' = importError,
      acSuggestions' = acSuggestions,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepUi,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
    }
  }

  action importAutocompleteTab = all {
    cliPhase == CliRunningTui,
    mode == ImportModal,
    acSuggestions.length() > 0,
    val chosen = acSuggestions[acHighlight]
    all {
      importPath' = chosen,
      importError' = ImpNoError,
      acSuggestions' = suggestionsForPath(chosen),
      acHighlight' = 0,
      mode' = ImportModal
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // Submitting a directory path descends into it without failing or closing modal.
  action importSubmitDirectory = all {
    cliPhase == CliRunningTui,
    mode == ImportModal,
    isDirPath(importPath),
    acSuggestions' = suggestionsForPath(importPath),
    acHighlight' = 0,
    importError' = ImpNoError,
    mode' = ImportModal,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // Submitting a valid JSON file merges into draft entries (updates matching, adds new, preserves absent).
  action importSubmitValidJson = all {
    cliPhase == CliRunningTui,
    mode == ImportModal,
    not(isDirPath(importPath)),
    files.keys().contains(importPath),
    val f = files.get(importPath)
    all {
      f.format == FmtJson,
      detectImportFormat(importPath) == FmtJson,
      val res = mergeEntries(entries, f.data, original, nextId)
      val changed = (res.added > 0) or (res.updated > 0)
      val isRoundTrip =
        (importPath == lastExportedPath)
        and (lastExportedFormat == FmtJson)
        and (lastExportedSourceEntries == entries)
      all {
        mode' = Browse,
        importError' = ImpNoError,
        lastImportedMap' = f.data,
        lastImportFormat' = FmtJson,
        lastImportWasJsonRoundTrip' = isRoundTrip,
        lastImportWasDotenvRoundTrip' = false,
        if (changed) all {
          entries' = res.merged,
          nextId' = res.nextId,
          undoStack' = undoStack.append(entries),
          redoStack' = List(),
          filterActive' = false,
          selectedIndex' = clampIndex(selectedIndex, res.merged.length()),
          statusMsg' = "Imported — press s to save.",
          preImportEntries' = entries,
          undoPushedByImport' = true,
          lastStepKind' = StepImportMerge
        } else all {
          entries' = entries,
          nextId' = nextId,
          undoStack' = undoStack,
          redoStack' = redoStack,
          filterActive' = filterActive,
          selectedIndex' = selectedIndex,
          statusMsg' = "Import matched current secret — no changes applied.",
          preImportEntries' = preImportEntries,
          undoPushedByImport' = false,
          lastStepKind' = StepImportNoOp
        }
      }
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    focusZone' = focusZone,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedFormat' = lastExportedFormat,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastStepWasUndoAfterImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // Submitting a valid POSIX `.env` (single-quoted) file merges text entries into draft
  // while preserving absent keys AND any existing binary keys untouched.
  action importSubmitValidDotenv = all {
    cliPhase == CliRunningTui,
    mode == ImportModal,
    not(isDirPath(importPath)),
    files.keys().contains(importPath),
    val f = files.get(importPath)
    all {
      f.format == FmtDotenv,
      detectImportFormat(importPath) == FmtDotenv,
      f.data.keys().forall(k => not(f.data.get(k).binary)),
      val res = mergeEntries(entries, f.data, original, nextId)
      val changed = (res.added > 0) or (res.updated > 0)
      val isRoundTrip =
        (importPath == lastExportedPath)
        and (lastExportedFormat == FmtDotenv)
        and (lastExportedSourceEntries == entries)
      all {
        mode' = Browse,
        importError' = ImpNoError,
        lastImportedMap' = f.data,
        lastImportFormat' = FmtDotenv,
        lastImportWasJsonRoundTrip' = false,
        lastImportWasDotenvRoundTrip' = isRoundTrip,
        if (changed) all {
          entries' = res.merged,
          nextId' = res.nextId,
          undoStack' = undoStack.append(entries),
          redoStack' = List(),
          filterActive' = false,
          selectedIndex' = clampIndex(selectedIndex, res.merged.length()),
          statusMsg' = "Imported — press s to save.",
          preImportEntries' = entries,
          undoPushedByImport' = true,
          lastStepKind' = StepImportMerge
        } else all {
          entries' = entries,
          nextId' = nextId,
          undoStack' = undoStack,
          redoStack' = redoStack,
          filterActive' = filterActive,
          selectedIndex' = selectedIndex,
          statusMsg' = "Import matched current secret — no changes applied.",
          preImportEntries' = preImportEntries,
          undoPushedByImport' = false,
          lastStepKind' = StepImportNoOp
        }
      }
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    focusZone' = focusZone,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedFormat' = lastExportedFormat,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastStepWasUndoAfterImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // Submitting missing/unsupported/malformed JSON or `.env` fails cleanly without mutating state.
  action importSubmitInvalid = {
    nondet err = Set(
      ImpMissingFile,
      ImpUnsupportedFormat,
      ImpInvalidJson,
      ImpInvalidBase64,
      ImpNonStringScalar,
      ImpBlankKey,
      ImpDuplicateTrimmedKey,
      ImpDotenvMissingEquals,
      ImpDotenvExportPrefix,
      ImpDotenvUnclosedQuote,
      ImpDotenvTrailingChars,
      ImpDotenvInvalidEscape,
      ImpDotenvMalformedLine
    ).oneOf()
    all {
      cliPhase == CliRunningTui,
      mode == ImportModal,
      not(isDirPath(importPath)),
      // Allow simulated parse/schema error for missing or unsupported files (e.g. YAML).
      if (files.keys().contains(importPath))
        not(isSupportedImportFile(importPath))
      else
        true,
      mode' = ImportModal,
      importError' = err,
      statusMsg' = "",
      cliCmd' = cliCmd,
      cliPhase' = cliPhase,
      stdoutHasTty' = stdoutHasTty,
      mockFlag' = mockFlag,
      hasSecret' = hasSecret,
      clusterSecret' = clusterSecret,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      filterActive' = filterActive,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      files' = files,
      exportFormat' = exportFormat,
      exportPath' = exportPath,
      exportError' = exportError,
      gitWarning' = gitWarning,
      exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
      exportSkippedCount' = exportSkippedCount,
      lastExportedPath' = lastExportedPath,
      lastExportedFormat' = lastExportedFormat,
      lastExportedSourceEntries' = lastExportedSourceEntries,
      lastExportWriteWasOverwrite' = false,
      lastExportTargetExistedBefore' = false,
      importPath' = importPath,
      acSuggestions' = acSuggestions,
      acHighlight' = acHighlight,
      lastImportedMap' = lastImportedMap,
      lastImportFormat' = lastImportFormat,
      lastImportWasJsonRoundTrip' = false,
      lastImportWasDotenvRoundTrip' = false,
      preImportEntries' = preImportEntries,
      undoPushedByImport' = false,
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepImportError,
      entriesBefore' = entries,
      originalBefore' = original,
      undoStackBefore' = undoStack,
      redoStackBefore' = redoStack,
      clusterSecretBefore' = clusterSecret,
      keyboardEnhanced' = keyboardEnhanced,
      lastKey' = KeyNone,
      focusZoneBefore' = focusZone
    }
  }

  action importCancel = all {
    cliPhase == CliRunningTui,
    mode == ImportModal,
    mode' = Browse,
    importError' = ImpNoError,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // ── Undo / Redo / ConfirmSave ─────────────────────────────────────────────

  action undo = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    undoStack.length() > 0,
    val prev = undoStack[undoStack.length() - 1]
    val wasAfterImport = (lastStepKind == StepImportMerge)
    all {
      entries' = prev,
      selectedIndex' = clampIndex(selectedIndex, prev.length()),
      undoStack' = undoStack.slice(0, undoStack.length() - 1),
      redoStack' = redoStack.append(entries),
      lastStepWasUndoAfterImport' = wasAfterImport,
      lastStepKind' = StepUndo
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    nextId' = nextId,
    filterActive' = filterActive,
    focusZone' = focusZone,
    mode' = Browse,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action redo = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    redoStack.length() > 0,
    val nxt = redoStack[redoStack.length() - 1]
    all {
      entries' = nxt,
      selectedIndex' = clampIndex(selectedIndex, nxt.length()),
      redoStack' = redoStack.slice(0, redoStack.length() - 1),
      undoStack' = undoStack.append(entries),
      lastStepWasUndoAfterImport' = false,
      lastStepKind' = StepRedo
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    nextId' = nextId,
    filterActive' = filterActive,
    focusZone' = focusZone,
    mode' = Browse,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action openConfirmSave = all {
    cliPhase == CliRunningTui,
    mode == Browse,
    hasSecret,
    isDirty(original, entries),
    not(hasBlankKeys(entries)),
    not(hasDuplicateKeys(entries)),
    mode' = ConfirmSave,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action confirmSave = all {
    cliPhase == CliRunningTui,
    mode == ConfirmSave,
    val newMap = entriesToMap(entries)
    val syncedEntries = entries.foldl(List(), (acc, e) => acc.append({ ...e, originalKey: e.key }))
    all {
      clusterSecret' = newMap,
      original' = newMap,
      entries' = syncedEntries,
      undoStack' = List(),
      redoStack' = List(),
      mode' = Browse,
      statusMsg' = "Saved",
      lastStepKind' = StepSave
    },
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    nextId' = nextId,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  action cancelConfirmSave = all {
    cliPhase == CliRunningTui,
    mode == ConfirmSave,
    mode' = Browse,
    cliCmd' = cliCmd,
    cliPhase' = cliPhase,
    stdoutHasTty' = stdoutHasTty,
    mockFlag' = mockFlag,
    hasSecret' = hasSecret,
    clusterSecret' = clusterSecret,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    filterActive' = filterActive,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    statusMsg' = statusMsg,
    files' = files,
    exportFormat' = exportFormat,
    exportPath' = exportPath,
    exportError' = exportError,
    gitWarning' = gitWarning,
    exportDotenvBinaryNotice' = exportDotenvBinaryNotice,
    exportSkippedCount' = exportSkippedCount,
    lastExportedPath' = lastExportedPath,
    lastExportedSourceEntries' = lastExportedSourceEntries,
    lastExportedFormat' = lastExportedFormat,
    lastExportWriteWasOverwrite' = false,
    lastExportTargetExistedBefore' = false,
    importPath' = importPath,
    importError' = importError,
    acSuggestions' = acSuggestions,
    acHighlight' = acHighlight,
    lastImportedMap' = lastImportedMap,
    lastImportFormat' = lastImportFormat,
    lastImportWasJsonRoundTrip' = false,
    lastImportWasDotenvRoundTrip' = false,
    preImportEntries' = preImportEntries,
    undoPushedByImport' = false,
    lastStepWasUndoAfterImport' = false,
    lastStepKind' = StepUi,
    entriesBefore' = entries,
    originalBefore' = original,
    undoStackBefore' = undoStack,
    redoStackBefore' = redoStack,
    clusterSecretBefore' = clusterSecret,
    keyboardEnhanced' = keyboardEnhanced,
    lastKey' = KeyNone,
    focusZoneBefore' = focusZone
  }

  // ── Next-state relation ───────────────────────────────────────────────────
  action step = any {
    cliBareNonTty,
    cliVersionOrHelp,
    cliRejectUnknownSubcommand,
    cliLaunchTui,
    toggleFocusZone,
    editDraftTextValue,
    openActionMenu,
    actionMenuSelectFile,
    actionMenuBack,
    actionMenuCancel,
    openExportModal,
    exportToggleFormat,
    exportSetPath,
    exportSubmit,
    exportConfirmOverwrite,
    exportDeclineOverwrite,
    exportCancel,
    openImportModal,
    importTypePrefix,
    importAutocompleteMove,
    importAutocompleteTab,
    importSubmitDirectory,
    importSubmitValidJson,
    importSubmitValidDotenv,
    importSubmitInvalid,
    importCancel,
    undo,
    redo,
    openConfirmSave,
    confirmSave,
    cancelConfirmSave
  }

  // ── Safety Invariants ─────────────────────────────────────────────────────

  // 1. Removed headless CLI subcommands always exit with error and never start the TUI.
  val invNoHeadlessSubcommands: bool =
    (cliCmd == CliUnknownSubcommand) implies (cliPhase == CliError)

  // 2. Bare launch without a stdout TTY always exits with error and never enters the TUI.
  val invBareNonTtyExitsError: bool =
    (cliCmd == CliBare and not(stdoutHasTty)) implies (cliPhase == CliError)

  // 3. Only JSON and .env export/import formats are reachable (no YAML format exists).
  val invNoYamlFormat: bool =
    (exportFormat == FmtJson or exportFormat == FmtDotenv)
    and (lastImportFormat == FmtJson or lastImportFormat == FmtDotenv)
    and files.keys().forall(p =>
      val f = files.get(p)
      f.format == FmtJson or f.format == FmtDotenv
    )

  // 4. Existing files are never overwritten without explicit overwrite confirmation.
  val invNoOverwriteWithoutConfirm: bool =
    (lastStepKind == StepExportWrite) implies not(lastExportTargetExistedBefore)

  // 5. Git-ignore warning matches target path state iff inside a git repo and not ignored.
  val invGitWarningExact: bool =
    (mode == ExportModal or mode == ExportConfirmOverwrite) implies (
      gitWarning == isGitWarningPath(exportPath)
    )

  // 6. Export never mutates draft entries, baseline original, undo/redo stacks, or cluster.
  val invExportNeverMutatesState: bool =
    (lastStepKind == StepExportWrite or lastStepKind == StepExportConfirmOverwrite) implies (
      entries == entriesBefore
      and original == originalBefore
      and undoStack == undoStackBefore
      and redoStack == redoStackBefore
      and clusterSecret == clusterSecretBefore
    )

  // 7. JSON export is lossless for both text and binary entries.
  val invExportJsonLossless: bool =
    (
      (lastStepKind == StepExportWrite or lastStepKind == StepExportConfirmOverwrite)
      and exportFormat == FmtJson
    ) implies (
      files.keys().contains(lastExportedPath)
      and files.get(lastExportedPath).data == entriesToMap(lastExportedSourceEntries)
      and files.get(lastExportedPath).skippedBinary == 0
    )

  // 8. .env export skips binary entries and records skipped count accurately.
  val invExportDotenvSkipsBinary: bool =
    (
      (lastStepKind == StepExportWrite or lastStepKind == StepExportConfirmOverwrite)
      and exportFormat == FmtDotenv
    ) implies (
      files.keys().contains(lastExportedPath)
      and files.get(lastExportedPath).data == textOnlyMap(entriesToMap(lastExportedSourceEntries))
      and files.get(lastExportedPath).skippedBinary == binaryKeyCount(entriesToMap(lastExportedSourceEntries))
    )

  // 9. Import (success, no-op, or error) never mutates the cluster directly.
  val invImportNeverMutatesCluster: bool =
    (
      lastStepKind == StepImportMerge
      or lastStepKind == StepImportNoOp
      or lastStepKind == StepImportError
    ) implies (clusterSecret == clusterSecretBefore)

  // 10. Only ConfirmSave mutates the cluster secret.
  val invOnlySaveMutatesCluster: bool =
    (lastStepKind != StepSave) implies (clusterSecret == clusterSecretBefore)

  // 11. Failed import stays in ImportModal and preserves draft entries and undo/redo stacks.
  val invFailedImportPreservesState: bool =
    (lastStepKind == StepImportError) implies (
      mode == ImportModal
      and entries == entriesBefore
      and undoStack == undoStackBefore
      and redoStack == redoStackBefore
    )

  // 12. No-op import closes modal and leaves entries and undo/redo stacks unchanged.
  val invNoOpImportPreservesState: bool =
    (lastStepKind == StepImportNoOp) implies (
      mode == Browse
      and entries == entriesBefore
      and undoStack == undoStackBefore
      and redoStack == redoStackBefore
    )

  // 13. Merging preserves all existing keys absent from the imported JSON file.
  val invMergePreservesAbsentKeys: bool =
    (lastStepKind == StepImportMerge) implies (
      entryKeys(entriesBefore).forall(k => entryKeys(entries).contains(k))
    )

  // 14. Merging applies every imported key with exact value and binary flag.
  val invMergeAppliesImportedKeys: bool =
    (lastStepKind == StepImportMerge) implies (
      val mergedMap = entriesToMap(entries)
      lastImportedMap.keys().forall(k =>
        mergedMap.keys().contains(k) and mergedMap.get(k) == lastImportedMap.get(k)
      )
    )

  // 15. A changing import pushes exactly one undo snapshot, clears redo and filter.
  val invChangingImportPushesSingleUndo: bool =
    (lastStepKind == StepImportMerge) implies (
      undoPushedByImport
      and undoStack.length() == undoStackBefore.length() + 1
      and undoStack[undoStack.length() - 1] == entriesBefore
      and redoStack.length() == 0
      and not(filterActive)
    )

  // 16. Importing a JSON file exported from the current draft is a no-op (no undo snapshot).
  val invJsonRoundTripIsNoOp: bool =
    lastImportWasJsonRoundTrip implies (
      lastStepKind == StepImportNoOp
      and entries == entriesBefore
      and undoStack == undoStackBefore
    )

  // 17. Importing a `.env` file exported from the current draft is a no-op
  //     (entries unchanged, zero undo snapshot pushed, binary keys preserved).
  val invDotenvRoundTripIsNoOp: bool =
    lastImportWasDotenvRoundTrip implies (
      lastStepKind == StepImportNoOp
      and entries == entriesBefore
      and undoStack == undoStackBefore
    )

  // 18. Merging a `.env` file preserves all existing binary keys untouched.
  val invDotenvImportPreservesBinaryKeys: bool =
    (lastStepKind == StepImportMerge and lastImportFormat == FmtDotenv) implies (
      listToSet(entriesBefore).filter(e => e.binary).forall(b =>
        listToSet(entries).contains(b)
      )
    )

  // 19. Format used for a valid import always matches filename format detection.
  val invImportFormatMatchesDetection: bool =
    (lastStepKind == StepImportMerge or lastStepKind == StepImportNoOp) implies (
      files.keys().contains(importPath)
      and lastImportFormat == detectImportFormat(importPath)
    )

  // 20. `Tab` in Browse mode always toggles focus zone and never opens ImportModal.
  val invTabTogglesFocusNeverImport: bool =
    (lastKey == KeyTab) implies (
      mode == Browse and focusZone != focusZoneBefore
    )

  // 21. The `:` -> `f` -> `e`/`i` Action Menu keys are distinct from `Tab` and
  //     from shell/readline/macOS-dead-key and ANSI CSI split traps (`Ctrl+E`,
  //     `Ctrl+I`, bare `B`, `H`, `[`), never toggle focus zone, and transition
  //     through ActionMenuRoot -> ActionMenuFile -> ExportModal/ImportModal
  //     (falling back to Browse with status when no secret is loaded).
  val invColonFileMenuDistinctKeys: bool = {
    val reservedTrapKeys: Set[LastKey] = Set(
      KeyTab,
      KeyCtrlE,
      KeyCtrlI,
      KeyBareB,
      KeyBareH,
      KeyBareLBracket
    )
    val menuKeys: Set[LastKey] = Set(KeyColon, KeyMenuF, KeyMenuE, KeyMenuI)
    (lastKey == KeyColon implies (
      focusZone == focusZoneBefore and mode == ActionMenuRoot
    ))
    and (lastKey == KeyMenuF implies (
      focusZone == focusZoneBefore and mode == ActionMenuFile
    ))
    and (lastKey == KeyMenuE implies (
      focusZone == focusZoneBefore
      and (hasSecret implies mode == ExportModal)
      and (not(hasSecret) implies mode == Browse)
    ))
    and (lastKey == KeyMenuI implies (
      focusZone == focusZoneBefore
      and (hasSecret implies mode == ImportModal)
      and (not(hasSecret) implies mode == Browse)
    ))
    and (menuKeys.size() == 4)
    and menuKeys.forall(k => not(reservedTrapKeys.contains(k)))
  }

  // 22. Undoing immediately after a changing import restores the exact pre-import draft.
  val invUndoRevertsImportExactly: bool =
    lastStepWasUndoAfterImport implies (entries == preImportEntries)

  // 18. Entry IDs remain unique, entries remain sorted by key, selection & autocomplete stay in bounds.
  val invUniqueEntryIds: bool =
    entryIds(entries).size() == entries.length()

  val invEntriesSortedByKey: bool =
    isSortedByKey(entries)

  val invSelectedIndexInBounds: bool =
    if (entries.length() == 0) selectedIndex == 0
    else selectedIndex >= 0 and selectedIndex < entries.length()

  val invAutocompleteInBounds: bool =
    mode == ImportModal implies (
      acSuggestions.length() <= MAX_VISIBLE_SUGGESTIONS
      and (if (acSuggestions.length() == 0) acHighlight == 0
           else acHighlight >= 0 and acHighlight < acSuggestions.length())
    )

  val allInvariants: bool = all {
    invNoHeadlessSubcommands,
    invBareNonTtyExitsError,
    invNoYamlFormat,
    invNoOverwriteWithoutConfirm,
    invGitWarningExact,
    invExportNeverMutatesState,
    invExportJsonLossless,
    invExportDotenvSkipsBinary,
    invImportNeverMutatesCluster,
    invOnlySaveMutatesCluster,
    invFailedImportPreservesState,
    invNoOpImportPreservesState,
    invMergePreservesAbsentKeys,
    invMergeAppliesImportedKeys,
    invChangingImportPushesSingleUndo,
    invJsonRoundTripIsNoOp,
    invDotenvRoundTripIsNoOp,
    invDotenvImportPreservesBinaryKeys,
    invImportFormatMatchesDetection,
    invTabTogglesFocusNeverImport,
    invColonFileMenuDistinctKeys,
    invUndoRevertsImportExactly,
    invUniqueEntryIds,
    invEntriesSortedByKey,
    invSelectedIndexInBounds,
    invAutocompleteInBounds
  }
}
