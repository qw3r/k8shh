// Formal state-machine specification of k8shh (Kubernetes Secret TUI editor).
//
// Models the Redux-style reducer (src/state/store.rs), merge-patch semantics
// (src/k8s/secrets.rs), backup staging (src/k8s/backups.rs), undo/redo,
// origin-aware ValueModal editing, and dirty-guard confirmation flows.
//
// Run:
//   quint typecheck spec/k8shh.qnt
//   quint run spec/k8shh.qnt --invariant=allInvariants --max-samples=2000 --max-steps=40

module k8shh {
  // ── Domain constants ──────────────────────────────────────────────────────
  val KEYS: Set[str] = Set("API_KEY", "DB_URL", "CONFIG_JSON", "FLIPPER_API_TOKEN", "NEW_KEY", "ALT_KEY")
  val SENSITIVE_KEYS: Set[str] = Set("API_KEY", "FLIPPER_API_TOKEN")
  // Keys with the `FLIPPER_` prefix (feature flags) are exempt from Smart masking.
  val FLIPPER_KEYS: Set[str] = Set("FLIPPER_API_TOKEN")
  val VALUES: Set[str] = Set("v1", "v2", "{a:1}", "{a:2}", "restored")

  // ── Types ─────────────────────────────────────────────────────────────────
  type EntryId = int

  type Entry = {
    id: EntryId,
    key: str,
    value: str,
    originalKey: str, // "" represents None (newly added entry)
    binary: bool
  }

  type FocusZone = ToolbarZone | EntriesList
  type MaskMode = Smart | Reveal | HideAll
  type ModalSub = ModalView | ModalEdit
  type EditOrigin = FromList | FromView
  type PendingAction = PendingQuit | PendingReset

  type ValueModalState = {
    entryId: EntryId,
    sub: ModalSub,
    origin: EditOrigin,
    initialVal: str,
    draft: str,
    jsonInvalid: bool
  }

  type Mode =
    | Browse
    | EditName(EntryId)
    | EditValue(EntryId)
    | ValueModal(ValueModalState)
    | ConfirmSave
    | ConfirmDiscard(PendingAction)
    | BackupModal
    | KeyDiff(EntryId)
    | Help

  type MergePatch = {
    upserts: str -> str,
    deletes: Set[str]
  }

  // ── State variables ───────────────────────────────────────────────────────
  var clusterSecret: str -> str
  var clusterBackups: List[str -> str]
  var original: List[Entry]
  var entries: List[Entry]
  var nextId: EntryId
  var undoStack: List[List[Entry]]
  var redoStack: List[List[Entry]]
  var focusZone: FocusZone
  var selectedIndex: int
  var maskMode: MaskMode
  var mode: Mode
  var exited: bool
  // Ghost variable: true iff clusterSecret was modified in the last step via confirmSave.
  var lastStepWasSave: bool

  // ── Pure helpers ──────────────────────────────────────────────────────────
  pure def listToSet(es: List[Entry]): Set[Entry] =
    es.foldl(Set(), (acc, e) => acc.union(Set(e)))

  pure def entryIds(es: List[Entry]): Set[EntryId] =
    listToSet(es).map(e => e.id)

  pure def findById(es: List[Entry], id: EntryId): Set[Entry] =
    listToSet(es).filter(e => e.id == id)

  pure def findOrigByKey(orig: List[Entry], k: str): Set[Entry] =
    listToSet(orig).filter(e => e.key == k)

  pure def entryIsChanged(orig: List[Entry], e: Entry): bool =
    if (e.originalKey == "") true
    else
      val matches = findOrigByKey(orig, e.originalKey)
      if (matches.size() == 0) true
      else matches.exists(o => o.key != e.key or (not(e.binary) and o.value != e.value))

  pure def isDirty(orig: List[Entry], cur: List[Entry]): bool =
    val anyEntryChanged = listToSet(cur).exists(e => entryIsChanged(orig, e))
    val keptOrigKeys = listToSet(cur).filter(e => e.originalKey != "").map(e => e.originalKey)
    val anyRemoved = listToSet(orig).exists(o => not(keptOrigKeys.contains(o.key)))
    anyEntryChanged or anyRemoved

  pure def hasBlankKeys(es: List[Entry]): bool =
    listToSet(es).exists(e => e.key == "")

  pure def hasDuplicateKeys(es: List[Entry]): bool =
    val nonBlank = listToSet(es).filter(e => e.key != "")
    nonBlank.map(e => e.key).size() < nonBlank.size()

  pure def buildMergePatch(orig: List[Entry], cur: List[Entry]): MergePatch = {
    val curSet = listToSet(cur)
    val curKeys = curSet.map(e => e.key)
    val origKeys = listToSet(orig).map(e => e.key)
    val changed = curSet.filter(e => not(e.binary) and entryIsChanged(orig, e))
    val upserts = changed.map(e => e.key).mapBy(k =>
      // When keys are unique, there is a unique changed entry with key k.
      changed.fold("", (acc, e) => if (e.key == k) e.value else acc)
    )
    val deletes = origKeys.exclude(curKeys)
    { upserts: upserts, deletes: deletes }
  }

  pure def applyPatch(secret: str -> str, patch: MergePatch): str -> str = {
    val remainingKeys = secret.keys().exclude(patch.deletes)
    val allKeys = remainingKeys.union(patch.upserts.keys())
    allKeys.mapBy(k =>
      if (patch.upserts.keys().contains(k)) patch.upserts.get(k)
      else secret.get(k)
    )
  }

  pure def clampIndex(idx: int, len: int): int =
    if (len <= 0) 0
    else if (idx < 0) 0
    else if (idx >= len) len - 1
    else idx

  pure def nextMaskMode(m: MaskMode): MaskMode =
    match m {
      | Smart => Reveal
      | Reveal => HideAll
      | HideAll => Smart
    }

  // Smart secret masking: masks sensitive keys, except `FLIPPER_*` env vars.
  pure def isMasked(key: str, m: MaskMode): bool =
    match m {
      | Reveal => false
      | HideAll => true
      | Smart => SENSITIVE_KEYS.contains(key) and not(FLIPPER_KEYS.contains(key))
    }

  pure def updateEntryById(es: List[Entry], id: EntryId, f: Entry => Entry): List[Entry] =
    es.foldl(List(), (acc, e) => acc.append(if (e.id == id) f(e) else e))

  pure def removeEntryById(es: List[Entry], id: EntryId): List[Entry] =
    es.foldl(List(), (acc, e) => if (e.id == id) acc else acc.append(e))

  pure def syncEntriesFromMap(es: List[Entry]): List[Entry] =
    es.foldl(List(), (acc, e) =>
      acc.append({ id: e.id, key: e.key, value: e.value, originalKey: e.key, binary: e.binary })
    )

  // Helper for unreachable match arms (satisfies Quint's effect checker).
  action disabled = all {
    false,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    mode' = mode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Init ──────────────────────────────────────────────────────────────────
  action init = {
    val initialEntries = List(
      { id: 1, key: "API_KEY", value: "v1", originalKey: "API_KEY", binary: false },
      { id: 2, key: "CONFIG_JSON", value: "{a:1}", originalKey: "CONFIG_JSON", binary: false },
      { id: 3, key: "BIN_CERT", value: "<bin>", originalKey: "BIN_CERT", binary: true },
      { id: 4, key: "FLIPPER_API_TOKEN", value: "v1", originalKey: "FLIPPER_API_TOKEN", binary: false }
    )
    val initialCluster = Map(
      "API_KEY" -> "v1",
      "CONFIG_JSON" -> "{a:1}",
      "BIN_CERT" -> "<bin>",
      "FLIPPER_API_TOKEN" -> "v1"
    )
    val initialBackup = Map(
      "API_KEY" -> "v2",
      "CONFIG_JSON" -> "{a:1}",
      "BIN_CERT" -> "<bin>",
      "FLIPPER_API_TOKEN" -> "v1"
    )
    all {
      clusterSecret' = initialCluster,
      clusterBackups' = List(initialBackup),
      original' = initialEntries,
      entries' = initialEntries,
      nextId' = 5,
      undoStack' = List(),
      redoStack' = List(),
      focusZone' = ToolbarZone,
      selectedIndex' = 0,
      maskMode' = Smart,
      mode' = Browse,
      exited' = false,
      lastStepWasSave' = false
    }
  }

  // ── Navigation & UI ───────────────────────────────────────────────────────
  action moveDown = all {
    not(exited),
    mode == Browse,
    if (focusZone == ToolbarZone) all {
      focusZone' = EntriesList,
      selectedIndex' = 0,
    } else all {
      focusZone' = EntriesList,
      selectedIndex' = clampIndex(selectedIndex + 1, entries.length()),
    },
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    maskMode' = maskMode,
    mode' = mode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action moveUp = all {
    not(exited),
    mode == Browse,
    if (focusZone == EntriesList and (selectedIndex == 0 or entries.length() == 0)) all {
      focusZone' = ToolbarZone,
      selectedIndex' = selectedIndex,
    } else if (focusZone == EntriesList) all {
      focusZone' = EntriesList,
      selectedIndex' = clampIndex(selectedIndex - 1, entries.length()),
    } else all {
      focusZone' = ToolbarZone,
      selectedIndex' = selectedIndex,
    },
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    maskMode' = maskMode,
    mode' = mode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action cycleMaskMode = all {
    not(exited),
    mode == Browse,
    maskMode' = nextMaskMode(maskMode),
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    mode' = mode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Inline editing (add, rename, value) ───────────────────────────────────
  action addEntry = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() < 5,
    val newEntry = { id: nextId, key: "", value: "", originalKey: "", binary: false }
    val newEntries = entries.append(newEntry)
    all {
      entries' = newEntries,
      nextId' = nextId + 1,
      selectedIndex' = newEntries.length() - 1,
      undoStack' = undoStack.append(entries),
      redoStack' = List(),
      mode' = EditName(nextId),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      focusZone' = focusZone,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action startEditName = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    all {
      not(sel.binary),
      mode' = EditName(sel.id),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action commitEditName = {
    nondet newKey = KEYS.oneOf()
    match mode {
      | EditName(eid) => all {
          not(exited),
          val isFreshBlank = findById(entries, eid).exists(e => e.originalKey == "" and e.key == "")
          val newEntries = updateEntryById(entries, eid, e => { ...e, key: newKey })
          val shouldPushUndo = newEntries != entries and not(isFreshBlank)
          all {
            entries' = newEntries,
            undoStack' = if (shouldPushUndo) undoStack.append(entries) else undoStack,
            redoStack' = if (shouldPushUndo) List() else redoStack,
            mode' = Browse,
            clusterSecret' = clusterSecret,
            clusterBackups' = clusterBackups,
            original' = original,
            nextId' = nextId,
            focusZone' = focusZone,
            selectedIndex' = selectedIndex,
            maskMode' = maskMode,
            exited' = exited,
            lastStepWasSave' = false
          }
        }
      | _ => disabled
    }
  }

  action startEditValue = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    all {
      not(sel.binary),
      mode' = EditValue(sel.id),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action commitEditValue = {
    nondet newVal = VALUES.oneOf()
    match mode {
      | EditValue(eid) => all {
          not(exited),
          val newEntries = updateEntryById(entries, eid, e => { ...e, value: newVal })
          all {
            entries' = newEntries,
            undoStack' = if (newEntries != entries) undoStack.append(entries) else undoStack,
            redoStack' = if (newEntries != entries) List() else redoStack,
            mode' = Browse,
            clusterSecret' = clusterSecret,
            clusterBackups' = clusterBackups,
            original' = original,
            nextId' = nextId,
            focusZone' = focusZone,
            selectedIndex' = selectedIndex,
            maskMode' = maskMode,
            exited' = exited,
            lastStepWasSave' = false
          }
        }
      | _ => disabled
    }
  }

  action cancelInlineEdit = all {
    not(exited),
    match mode {
      | EditName(_) => true
      | EditValue(_) => true
      | _ => false
    },
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Value modal (origin-aware Esc + JSON validation + no-op preservation) ─
  action openValueModalView = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    all {
      mode' = ValueModal({
        entryId: sel.id,
        sub: ModalView,
        origin: FromView,
        initialVal: sel.value,
        draft: sel.value,
        jsonInvalid: false
      }),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action openValueModalEdit = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    all {
      not(sel.binary),
      mode' = ValueModal({
        entryId: sel.id,
        sub: ModalEdit,
        origin: FromList,
        initialVal: sel.value,
        draft: sel.value,
        jsonInvalid: false
      }),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action valueModalSwitchToEdit = match mode {
    | ValueModal(vm) => all {
        not(exited),
        vm.sub == ModalView,
        findById(entries, vm.entryId).exists(e => not(e.binary)),
        mode' = ValueModal({ ...vm, sub: ModalEdit, origin: FromView }),
        clusterSecret' = clusterSecret,
        clusterBackups' = clusterBackups,
        original' = original,
        entries' = entries,
        nextId' = nextId,
        undoStack' = undoStack,
        redoStack' = redoStack,
        focusZone' = focusZone,
        selectedIndex' = selectedIndex,
        maskMode' = maskMode,
        exited' = exited,
        lastStepWasSave' = false
      }
    | _ => disabled
  }

  action valueModalType = {
    nondet newDraft = VALUES.oneOf()
    nondet invalid = Set(true, false).oneOf()
    match mode {
      | ValueModal(vm) => all {
          not(exited),
          vm.sub == ModalEdit,
          mode' = ValueModal({ ...vm, draft: newDraft, jsonInvalid: invalid }),
          clusterSecret' = clusterSecret,
          clusterBackups' = clusterBackups,
          original' = original,
          entries' = entries,
          nextId' = nextId,
          undoStack' = undoStack,
          redoStack' = redoStack,
          focusZone' = focusZone,
          selectedIndex' = selectedIndex,
          maskMode' = maskMode,
          exited' = exited,
          lastStepWasSave' = false
        }
      | _ => disabled
    }
  }

  action valueModalEsc = match mode {
    | ValueModal(vm) => all {
        not(exited),
        if (vm.sub == ModalView) all {
          mode' = Browse,
          entries' = entries,
          undoStack' = undoStack,
          redoStack' = redoStack,
        } else if (vm.jsonInvalid) all {
          // Stay in edit mode when JSON is invalid.
          mode' = ValueModal(vm),
          entries' = entries,
          undoStack' = undoStack,
          redoStack' = redoStack,
        } else {
          // Commit draft (if unchanged, preserves initialVal byte-for-byte).
          val committedVal = if (vm.draft == vm.initialVal) vm.initialVal else vm.draft
          val newEntries = updateEntryById(entries, vm.entryId, e => { ...e, value: committedVal })
          all {
            entries' = newEntries,
            undoStack' = if (newEntries != entries) undoStack.append(entries) else undoStack,
            redoStack' = if (newEntries != entries) List() else redoStack,
            mode' = if (vm.origin == FromView)
              ValueModal({ ...vm, sub: ModalView, initialVal: committedVal, draft: committedVal })
            else Browse,
          }
        },
        clusterSecret' = clusterSecret,
        clusterBackups' = clusterBackups,
        original' = original,
        nextId' = nextId,
        focusZone' = focusZone,
        selectedIndex' = selectedIndex,
        maskMode' = maskMode,
        exited' = exited,
        lastStepWasSave' = false
      }
    | _ => disabled
  }

  // ── Delete, Undo, Redo ────────────────────────────────────────────────────
  action deleteSelected = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    val isFreshBlank = sel.originalKey == "" and sel.key == ""
    val newEntries = removeEntryById(entries, sel.id)
    all {
      entries' = newEntries,
      selectedIndex' = clampIndex(selectedIndex, newEntries.length()),
      undoStack' = if (isFreshBlank) undoStack else undoStack.append(entries),
      redoStack' = if (isFreshBlank) redoStack else List(),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      nextId' = nextId,
      focusZone' = focusZone,
      maskMode' = maskMode,
      mode' = mode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action undo = all {
    not(exited),
    mode == Browse,
    undoStack.length() > 0,
    val prev = undoStack[undoStack.length() - 1]
    all {
      entries' = prev,
      selectedIndex' = clampIndex(selectedIndex, prev.length()),
      undoStack' = undoStack.slice(0, undoStack.length() - 1),
      redoStack' = redoStack.append(entries),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      nextId' = nextId,
      focusZone' = focusZone,
      maskMode' = maskMode,
      mode' = mode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action redo = all {
    not(exited),
    mode == Browse,
    redoStack.length() > 0,
    val nxt = redoStack[redoStack.length() - 1]
    all {
      entries' = nxt,
      selectedIndex' = clampIndex(selectedIndex, nxt.length()),
      redoStack' = redoStack.slice(0, redoStack.length() - 1),
      undoStack' = undoStack.append(entries),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      nextId' = nextId,
      focusZone' = focusZone,
      maskMode' = maskMode,
      mode' = mode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  // ── Key diff & Help modals ────────────────────────────────────────────────
  action openKeyDiff = all {
    not(exited),
    mode == Browse,
    focusZone == EntriesList,
    entries.length() > 0,
    val sel = entries[selectedIndex]
    all {
      entryIsChanged(original, sel),
      mode' = KeyDiff(sel.id),
      clusterSecret' = clusterSecret,
      clusterBackups' = clusterBackups,
      original' = original,
      entries' = entries,
      nextId' = nextId,
      undoStack' = undoStack,
      redoStack' = redoStack,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = false
    }
  }

  action closeKeyDiff = all {
    not(exited),
    match mode { | KeyDiff(_) => true | _ => false },
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action openHelp = all {
    not(exited),
    mode == Browse,
    mode' = Help,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action closeHelp = all {
    not(exited),
    mode == Help,
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Backups (staged into working copy; never mutates cluster directly) ────
  action openBackups = all {
    not(exited),
    mode == Browse,
    clusterBackups.length() > 0,
    mode' = BackupModal,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action restoreBackupKey = all {
    not(exited),
    mode == BackupModal,
    clusterBackups.length() > 0,
    val snap = clusterBackups[0]
    all {
      snap.keys().contains("API_KEY"),
      findById(entries, 1).exists(e => e.key == "API_KEY"),
      val restoredVal = snap.get("API_KEY")
      val newEntries = updateEntryById(entries, 1, e =>
        if (e.binary) e else { ...e, value: restoredVal }
      )
      all {
        entries' = newEntries,
        undoStack' = if (newEntries != entries) undoStack.append(entries) else undoStack,
        redoStack' = if (newEntries != entries) List() else redoStack,
        mode' = BackupModal,
        clusterSecret' = clusterSecret,
        clusterBackups' = clusterBackups,
        original' = original,
        nextId' = nextId,
        focusZone' = focusZone,
        selectedIndex' = selectedIndex,
        maskMode' = maskMode,
        exited' = exited,
        lastStepWasSave' = false
      }
    }
  }

  action closeBackups = all {
    not(exited),
    mode == BackupModal,
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Save & Merge Patch ────────────────────────────────────────────────────
  action openConfirmSave = all {
    not(exited),
    mode == Browse,
    isDirty(original, entries),
    not(hasBlankKeys(entries)),
    not(hasDuplicateKeys(entries)),
    mode' = ConfirmSave,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action confirmSave = all {
    not(exited),
    mode == ConfirmSave,
    val patch = buildMergePatch(original, entries)
    val synced = syncEntriesFromMap(entries)
    all {
      clusterBackups' = List(clusterSecret).concat(clusterBackups),
      clusterSecret' = applyPatch(clusterSecret, patch),
      original' = synced,
      entries' = synced,
      undoStack' = List(),
      redoStack' = List(),
      mode' = Browse,
      nextId' = nextId,
      focusZone' = focusZone,
      selectedIndex' = selectedIndex,
      maskMode' = maskMode,
      exited' = exited,
      lastStepWasSave' = true
    }
  }

  action cancelConfirmSave = all {
    not(exited),
    mode == ConfirmSave,
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Dirty-guarded Quit & Reset ────────────────────────────────────────────
  action requestQuit = all {
    not(exited),
    mode == Browse,
    if (isDirty(original, entries)) all {
      mode' = ConfirmDiscard(PendingQuit),
      exited' = false,
    } else all {
      mode' = Browse,
      exited' = true,
    },
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    lastStepWasSave' = false
  }

  action requestReset = all {
    not(exited),
    mode == Browse,
    isDirty(original, entries),
    mode' = ConfirmDiscard(PendingReset),
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  action confirmDiscard = match mode {
    | ConfirmDiscard(pending) => all {
        not(exited),
        if (pending == PendingQuit) all {
          exited' = true,
          entries' = entries,
          selectedIndex' = selectedIndex,
          undoStack' = undoStack,
          redoStack' = redoStack,
          mode' = Browse,
        } else all {
          exited' = false,
          entries' = original,
          selectedIndex' = clampIndex(selectedIndex, original.length()),
          undoStack' = if (entries != original) undoStack.append(entries) else undoStack,
          redoStack' = if (entries != original) List() else redoStack,
          mode' = Browse,
        },
        clusterSecret' = clusterSecret,
        clusterBackups' = clusterBackups,
        original' = original,
        nextId' = nextId,
        focusZone' = focusZone,
        maskMode' = maskMode,
        lastStepWasSave' = false
      }
    | _ => disabled
  }

  action cancelDiscard = all {
    not(exited),
    match mode { | ConfirmDiscard(_) => true | _ => false },
    mode' = Browse,
    clusterSecret' = clusterSecret,
    clusterBackups' = clusterBackups,
    original' = original,
    entries' = entries,
    nextId' = nextId,
    undoStack' = undoStack,
    redoStack' = redoStack,
    focusZone' = focusZone,
    selectedIndex' = selectedIndex,
    maskMode' = maskMode,
    exited' = exited,
    lastStepWasSave' = false
  }

  // ── Next-state relation ───────────────────────────────────────────────────
  action step = any {
    moveDown,
    moveUp,
    cycleMaskMode,
    addEntry,
    startEditName,
    commitEditName,
    startEditValue,
    commitEditValue,
    cancelInlineEdit,
    openValueModalView,
    openValueModalEdit,
    valueModalSwitchToEdit,
    valueModalType,
    valueModalEsc,
    deleteSelected,
    undo,
    redo,
    openKeyDiff,
    closeKeyDiff,
    openHelp,
    closeHelp,
    openBackups,
    restoreBackupKey,
    closeBackups,
    openConfirmSave,
    confirmSave,
    cancelConfirmSave,
    requestQuit,
    requestReset,
    confirmDiscard,
    cancelDiscard,
  }

  // ── Safety Invariants ─────────────────────────────────────────────────────
  val invUniqueEntryIds: bool =
    entryIds(entries).size() == entries.length()

  val invSelectedIndexInBounds: bool =
    if (entries.length() == 0) selectedIndex == 0
    else selectedIndex >= 0 and selectedIndex < entries.length()

  val invActiveEntryExists: bool =
    match mode {
      | EditName(eid) => entryIds(entries).contains(eid)
      | EditValue(eid) => entryIds(entries).contains(eid)
      | ValueModal(vm) => entryIds(entries).contains(vm.entryId)
      | KeyDiff(eid) => entryIds(entries).contains(eid)
      | _ => true
    }

  val invNoSaveWithInvalidKeys: bool =
    mode == ConfirmSave implies (
      isDirty(original, entries)
      and not(hasBlankKeys(entries))
      and not(hasDuplicateKeys(entries))
    )

  val invBinaryValuesNeverMutated: bool =
    listToSet(entries).filter(e => e.binary).forall(e => e.value == "<bin>")

  val invCleanEntriesHaveEmptyPatch: bool =
    not(isDirty(original, entries)) implies (
      val p = buildMergePatch(original, entries)
      p.upserts.keys().size() == 0 and p.deletes.size() == 0
    )

  val invClusterMatchesOriginalAfterSave: bool =
    lastStepWasSave implies (
      listToSet(original).forall(e =>
        clusterSecret.keys().contains(e.key) and clusterSecret.get(e.key) == e.value
      )
    )

  val invFlipperIgnoredBySmartMask: bool =
    maskMode == Smart implies
      listToSet(entries)
        .filter(e => FLIPPER_KEYS.contains(e.key))
        .forall(e => not(isMasked(e.key, maskMode)))

  val allInvariants: bool = all {
    invUniqueEntryIds,
    invSelectedIndexInBounds,
    invActiveEntryExists,
    invNoSaveWithInvalidKeys,
    invBinaryValuesNeverMutated,
    invCleanEntriesHaveEmptyPatch,
    invClusterMatchesOriginalAfterSave,
    invFlipperIgnoredBySmartMask,
  }
}
