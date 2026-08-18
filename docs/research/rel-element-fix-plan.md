# Fix: Parse `<rel>` Family Relationship Element in GRAMPS XML

## Root Cause Analysis

### Symptoms

When running `gramps_to_zola` on a real `.gramps` file (GRAMPS XML 1.7.1), three warnings are emitted:

```
[2026-08-18T00:30:10Z WARN  gramps_to_zola::parser] Unknown XML element <rel>
[2026-08-18T00:30:10Z WARN  gramps_to_zola::parser] Unknown XML element <rel>
[2026-08-18T00:30:10Z WARN  gramps_to_zola::parser] Unknown XML element <rel>
```

Each warning corresponds to one `<family>` element in the source data.

### Cause

The GRAMPS XML 1.7.x DTD (confirmed against the [official Gramps source](https://github.com/gramps-project/gramps/blob/master/data/grampsxml.dtd)) specifies that a family's relationship type is expressed via an empty `<rel>` element with a required `type` attribute:

```dtd
<!ELEMENT family (rel?, father?, mother?, eventref*, lds_ord*, objref*,
                  childref*, attribute*, noteref*, citationref*, tagref*)>
<!ELEMENT rel EMPTY>
<!ATTLIST rel
        type CDATA #REQUIRED>
```

Real Gramps exports produce:

```xml
<family handle="_f001" id="F0000" change="1704067200">
  <rel type="Unknown"/>
  <father hlink="..."/>
  ...
</family>
```

However, the parser at `src/parser.rs` does **not** handle `<rel>` in its `handle_start()` match statement. The element falls through to the `_ =>` catch-all, which logs a warning and discards the data.

Meanwhile, the parser does handle `<type>Married</type>` inside families via `TextTarget::Type` in `handle_text()`. This format was derived from the **test fixture** (`tests/fixtures/minimal.gramps`), which uses a non-standard representation:

```xml
<!-- Test fixture (non-standard per DTD) -->
<family handle="_f001" id="F0000" change="1704067200">
  <type>Married</type>
  ...
</family>
```

The DTD shows no `<type>` child element for `<family>` — `<type>` is a generic text element used in other contexts (event types, name types, etc.), but the family relationship type is **exclusively** expressed via `<rel>`.

### Impact

1. **Lost data:** The family `rel_type` field remains an empty string `""` instead of being populated with values like `"Unknown"`, `"Married"`, etc.
2. **Warning noise:** Users see warnings that may cause concern about data integrity.
3. **Degraded output:** Family pages display a blank relationship type instead of the actual value from the Gramps database.

---

## Comprehensive XML Element Audit

### Elements in user's data file vs parser coverage

| Element | In user data? | Handled by parser? | Status |
|---|---|---|---|
| `childof` | ✅ 3× | ✅ | `handle_start` extracts `hlink` |
| `childref` | ✅ 3× | ✅ | `handle_start` extracts attributes |
| `created` | ✅ 1× | ✅ | Listed as known no-op |
| `database` | ✅ 1× | ✅ | Extracts `xmlns` attr |
| `dateval` | ✅ 5× | ✅ | Extracts `val` attr inside events |
| `event` | ✅ 5× | ✅ | `EventBuilder` |
| `eventref` | ✅ 5× | ✅ | Extracts `hlink` + `role` |
| `events` | ✅ 1× | ✅ | Container no-op |
| `families` | ✅ 1× | ✅ | Container no-op |
| `family` | ✅ 3× | ✅ | `FamilyBuilder` |
| `father` | ✅ 3× | ✅ | Extracts `hlink` |
| `first` | ✅ 5× | ✅ | `TextTarget::FirstName` |
| `gender` | ✅ 5× | ✅ | `TextTarget::Gender` |
| `header` | ✅ 1× | ✅ | Known no-op |
| `mother` | ✅ 1× | ✅ | Extracts `hlink` |
| `name` | ✅ 5× | ✅ | Guarded by `current_person` |
| `note` | ✅ 1× | ✅ | `NoteBuilder` |
| `noteref` | ✅ 5× | ✅ | Extracts `hlink` |
| `notes` | ✅ 1× | ✅ | Container no-op |
| `parentin` | ✅ 4× | ✅ | Extracts `hlink` |
| `people` | ✅ 1× | ✅ | Container no-op |
| `person` | ✅ 5× | ✅ | `PersonBuilder` |
| `place` | ✅ 5× | ✅ | Extracts `hlink` inside events |
| `placeobj` | ✅ 4× | ✅ | `PlaceBuilder` |
| `places` | ✅ 1× | ✅ | Container no-op |
| `pname` | ✅ 4× | ✅ | Extracts `value` attr |
| **`rel`** | **✅ 3×** | **❌** | **⚠ Falls to `_ =>` catch-all → warning** |
| `researcher` | ✅ 1× | ✅ | Known no-op |
| `surname` | ✅ 5× | ✅ | `TextTarget::Surname` |
| `text` | ✅ 5× | ✅ | Inside notes |
| `type` | ✅ 5× | ✅ | `TextTarget::Type` (events only) |

**Result: 30/31 elements handled. Only `<rel>` is unknown.**

### Elements in GRAMPS DTD (1.7.2) NOT present in this user's data

These are defined in the DTD but absent from the current data file. They would trigger the unknown-element warning if they appeared in a larger export:

| Element | Context | Handled? |
|---|---|---|
| `address` | Inside `person`, `family` | **❌** |
| `attribute` | Inside `person`, `family`, `event`, `source`, etc. | **❌** |
| `call` | Inside `name` (nickname) | TextTarget defined but not wired for expand_empty |
| `cause` | Inside `event` | **❌** |
| `citationref` | Inside most objects | **❌** |
| `coord` | Inside `placeobj` / `location` | **❌** |
| `daterange` / `datespan` / `datestr` | Date variants alongside `dateval` | **❌** |
| `lds_ord` | Inside `person`, `family` | **❌** |
| `personref` | Inside `person` | **❌** |
| `tagref` | Inside most objects | **❌** |
| `mediapath` | Inside `header` | **❌** |

These are **out of scope** for this fix. They should be addressed in future work as the need arises.

---

## Fix Plan

### Approach: Standard DTD format only

Replace the non-standard `<type>Married</type>` handling inside families with the standard `<rel type="Married"/>` parsing. Update the test fixture and all related tests.

**Rationale:** The user chose "Standard format only" because:

- The GRAMPS DTD is the authoritative specification
- Real Gramps exports always produce `<rel>`, never `<type>` inside families
- Keeping both formats would perpetuate ambiguity and complicate future maintenance

### Implementation Steps

#### Step 1: Add `<rel>` handling to `handle_start()`

**File:** `src/parser.rs`

In the `handle_start()` function, add an arm for `"rel"` before the `_ =>` catch-all:

```rust
"rel" => {
    if let Some(ref mut family) = st.current_family {
        if let Some(rel_type) = get_attr(e, b"type") {
            family.rel_type = rel_type;
        }
    }
}
```

**Why this works:**

- `<rel>` is an empty element (self-closing). With `expand_empty_elements(true)`, quick-xml emits Start+End events. The `type` attribute is present on the Start event.
- The `if let Some(ref mut family)` guard ensures we only capture `<rel>` when inside a `<family>` element, using the same idiomatic pattern as the existing `"father"` and `"mother"` arms. This avoids `unwrap()` entirely.
- The `rel_type` field is set directly from the attribute, replacing the previous flow through `TextTarget::Type` + `handle_text()`.

**No change needed in `handle_end()`:** Since `<rel>` is empty, there's nothing to finalize — the attribute was already extracted in `handle_start()`.

**Defensive additions:**

1. **`handle_empty()` —** The parser maintains a parallel `handle_empty()` function as a defensive fallback (see the comment at line 211 of `src/parser.rs`). Every other empty element (`eventref`, `childref`, `father`, `mother`, etc.) has duplicate handling in both functions. Add an identical arm to `handle_empty()`:

    ```rust
    "rel" => {
        if let Some(ref mut family) = st.current_family {
            if let Some(rel_type) = get_attr(e, b"type") {
                family.rel_type = rel_type;
            }
        }
    }
    ```

    This keeps parsing correct even if `expand_empty_elements` is later set to `false`.

2. **Dead code cleanup in `handle_text()` —** The `TextTarget::Type` handler currently has:

    ```rust
    Some(TextTarget::Type) => {
        if let Some(ref mut ev) = st.current_event {
            ev.event_type = trimmed;
        } else if let Some(ref mut f) = st.current_family {
            f.rel_type = trimmed;  // ← becomes unreachable after the fix
        }
    }
    ```

    Remove the `else if let Some(ref mut f) = st.current_family` branch, since `<type>` never appears inside `<family>` in real GRAMPS XML per the DTD. The `TextTarget::Type` arm continues to work for events.

#### Step 2: Update test fixture (`minimal.gramps`)

**File:** `tests/fixtures/minimal.gramps`

Replace the family's `<type>Married</type>` with `<rel type="Married"/>`:

```diff
     <family handle="_f001" id="F0000" change="1704067200">
-      <type>Married</type>
+      <rel type="Married"/>
       <father hlink="_p003"/>
       <mother hlink="_p002"/>
       <childref hlink="_p001" fatherrel="Birth" motherrel="Birth"/>
```

**Verify:** The `rel_type` field still contains `"Married"` — the data flow is the same, just the source element changed.

#### Step 3: Verify all tests still pass

The following tests check `rel_type` and must continue to pass:

| Test | File | Field checked | Expected value |
|---|---|---|---|
| `test_parse_minimal_success` | `src/parser.rs` | `fam.rel_type` | `"Married"` |
| `family_page_has_expected_frontmatter` | `src/generator/family.rs` | `properties["Rel type"]` | `"Married"` |
| Any integration tests | `tests/integration.rs` | Check the family page output | Must match |

**New edge-case tests to add in `src/parser.rs`:**

| Test | What it verifies |
|---|---|
| `test_rel_outside_family_is_ignored` | A `<rel type="Married"/>` placed outside any `<family>` element does not set `rel_type` on any family, and does not cause a panic. |
| `test_rel_without_type_falls_back_to_empty` | A `<rel>` element with no `type` attribute leaves `rel_type` as `""` (graceful degradation). |
| `test_family_without_rel_has_empty_rel_type` | A family that has no `<rel>` child element (valid per DTD `rel?` cardinality) keeps `rel_type` as `""`. |

**Note:** No model changes are needed — `Family.rel_type` already exists as `pub rel_type: String`. The implementation step only changes HOW this field gets populated (via `<rel>` attribute instead of `<type>` text content).

#### Step 4: Run the full test suite

```bash
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

#### Step 5: Run against the real data file

```bash
cargo run --release /home/tr/Documents/gramps03/data.gramps /tmp/test-site/
```

Verify:

- No `Unknown XML element <rel>` warnings appear
- Family pages in `/tmp/test-site/content/families/` show the correct relationship type

### Edge Cases Considered

| Edge case | Behavior | Correctness |
|---|---|---|
| `<rel>` outside of `<family>` | Guard `if st.current_family.is_some()` prevents misattribution | ✅ |
| `<rel>` with an empty/absent `type` attr | `get_attr` returns `None`, arm doesn't set `rel_type`, stays at default `""` | ✅ (graceful degradation) |
| `<rel>` with non-standard attr values (e.g. `type=""`) | `get_attr` returns `Some("")`, rel_type is set to empty string same as before | ✅ |
| Multiple `<rel>` elements inside one family | Each call overwrites previous — last one wins | ✅ (matches DTD cardinality: `rel?` = zero or one) |
| Test fixture using `<type>` format | **Fixture is updated** to use `<rel>` format | ✅ |
| Existing databases using `<type>` format | **Not supported.** Such files were not produced by any standard Gramps version | ⚠ Acceptable trade-off |

---

## Appendix: DTD Excerpt

Relevant section from the GRAMPS XML 1.7.2 DTD (identical structure in 1.7.1):

```dtd
<!ELEMENT family (rel?, father?, mother?, eventref*, lds_ord*, objref*,
                  childref*, attribute*, noteref*, citationref*, tagref*)>
<!ATTLIST family
        id        CDATA #IMPLIED
        handle    ID    #REQUIRED
        priv      (0|1) #IMPLIED
        change    CDATA #REQUIRED
>

<!ELEMENT rel EMPTY>
<!ATTLIST rel
        type CDATA #REQUIRED>
```

The `type` attribute values are controlled vocabulary: `"Unknown"`, `"Married"`, `"Unmarried"`, `"Civil Union"`, etc.
