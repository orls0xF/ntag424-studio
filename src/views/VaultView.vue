<script setup lang="ts">
// Your keys (the vault), as a drawer in two zones. INFO: the keys file (state,
// path), one row per tag (name, UID, Key 0 state, the five key slots in their
// colours) and, on request, its key history (version, status, value masked
// again after 20 s). ACTIONS (footer): unlock / open / new file, or back up,
// change password, add key, lock. Per-item buttons (Edit, History, Show, Copy,
// Use) are real bordered buttons next to their item.
import { computed, onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
import {
  Copy, DatabaseBackup, Eye, EyeOff, FilePlus, FolderOpen, LoaderCircle, Lock, LockOpen, Nfc, Pencil, Plus, RectangleEllipsis, Search,
} from '@lucide/vue';
import * as api from '../lib/api';
import type { KeyStatus, VaultEntry, VaultKeyMeta } from '../lib/types';
import { isDemo } from '../lib/bridge';
import { copyText } from '../lib/clipboard';
import { normalizeHex, spacedHex } from '../lib/hex';
import { pickBackupPath, pickVaultToCreate, pickVaultToOpen } from '../lib/dialogs';
import { app, call, refreshVault, run, tagUid } from '../state/app';
import { plainError } from '../lib/plainErrors';
import { isFactoryRecord, noteForKey } from '../state/knownKeys';
import { toast } from '../state/toasts';
import { settings } from '../state/settings';
import PanelZones from '../chip/panel/PanelZones.vue';
import EmptyState from '../components/EmptyState.vue';
import Modal from '../components/Modal.vue';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import { keyColor, keyInk, keyShort as keyLabel } from '../chip/keys';


const unlocked = computed(() => !!app.vault?.unlocked);

// ---- Create / open
const pwOpen = ref(false);
const pwMode = ref<'create' | 'open'>('open');
const pwPath = ref('');
const password = ref('');
const password2 = ref('');
const pwBusy = ref(false);
/** Why the last try failed (wrong password…), shown in the dialog. */
const pwFail = ref<string | null>(null);
watch(pwOpen, () => (pwFail.value = null));
const pwError = computed(() => {
  if (pwMode.value === 'open') return password.value ? null : 'Enter password';
  if (!password.value) return 'Enter password';
  if (password.value !== password2.value) return 'Passwords differ';
  return null;
});

async function startCreate() {
  const p = await pickVaultToCreate();
  if (!p) return;
  pwMode.value = 'create';
  pwPath.value = p;
  password.value = '';
  password2.value = '';
  pwOpen.value = true;
}
async function startOpen() {
  const p = await pickVaultToOpen(app.vault?.path);
  if (!p) return;
  openWithPath(p);
}
function openWithPath(p: string) {
  pwMode.value = 'open';
  pwPath.value = p;
  password.value = '';
  pwOpen.value = true;
}
async function submitPassword() {
  if (pwError.value) return;
  pwBusy.value = true;
  const create = pwMode.value === 'create';
  try {
    const pw = password.value;
    await call(() => (create ? api.vaultCreate(pwPath.value, pw) : api.vaultOpen(pwPath.value, pw)));
    toast('ok', create ? 'Keys file created' : 'Your keys unlocked');
    pwOpen.value = false;
    password.value = '';
    password2.value = '';
    await refreshVault();
  } catch (e) {
    password.value = '';
    password2.value = '';
    pwFail.value = plainError(e);
  } finally {
    pwBusy.value = false;
  }
}

async function lock() {
  maskAll();
  await run(() => api.vaultLock(), { success: 'Your keys locked', noSessionSync: true });
  await refreshVault();
}

async function backup() {
  const dest = await pickBackupPath();
  if (!dest) return;
  const ok = await run(
    async () => {
      await api.vaultBackup(dest);
      return true;
    },
    { context: 'Backup', noSessionSync: true },
  );
  if (ok) toast('ok', 'Backup written', dest);
}

// ---- Change password
const cpOpen = ref(false);
const cpOld = ref('');
const cpNew = ref('');
const cpNew2 = ref('');
const cpBusy = ref(false);
const cpFail = ref<string | null>(null);
watch(cpOpen, () => (cpFail.value = null));
const cpError = computed(() => {
  if (!cpOld.value) return 'Enter current password';
  if (!cpNew.value) return 'Enter new password';
  if (cpNew.value !== cpNew2.value) return 'Passwords differ';
  return null;
});
async function changePassword() {
  if (cpError.value) return;
  cpBusy.value = true;
  try {
    await call(() => api.vaultChangePassword(cpOld.value, cpNew.value));
    toast('ok', 'Password changed');
    cpOpen.value = false;
  } catch (e) {
    cpFail.value = plainError(e);
  } finally {
    cpOld.value = cpNew.value = cpNew2.value = '';
    cpBusy.value = false;
  }
}

// ---- Entries
const query = ref('');
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  const list = [...app.vaultEntries].sort((a, b) => (a.uid === tagUid.value ? -1 : b.uid === tagUid.value ? 1 : b.updatedAt.localeCompare(a.updatedAt)));
  if (!q) return list;
  return list.filter((e) => e.uid.toLowerCase().includes(q) || e.label.toLowerCase().includes(q) || e.notes.toLowerCase().includes(q));
});

/**
 * Rows grouped by key number, current key first. `current` marks the record a
 * plain vault reference resolves to (active, else newest pending); every row
 * can be revealed and copied by its id.
 */
function keyRows(e: VaultEntry): (VaultKeyMeta & { current: boolean })[] {
  const out: (VaultKeyMeta & { current: boolean })[] = [];
  for (let n = 0; n < 5; n++) {
    const ks = e.keys.filter((k) => k.keyNo === n);
    const rank = (s: KeyStatus) => (s === 'active' ? 0 : s === 'pending' ? 1 : 2);
    ks.sort((a, b) => rank(a.status) - rank(b.status) || b.createdAt.localeCompare(a.createdAt));
    const cur = ks.find((k) => k.status === 'active') ?? ks.find((k) => k.status === 'pending') ?? null;
    for (const k of ks) out.push({ ...k, current: k === cur });
  }
  return out;
}

// ---- Edit label / notes
const editUid = ref<string | null>(null);
const editLabel = ref('');
const editNotes = ref('');
function startEdit(e: VaultEntry) {
  editUid.value = e.uid;
  editLabel.value = e.label;
  editNotes.value = e.notes;
}
async function saveEdit() {
  const uid = editUid.value;
  if (!uid) return;
  const r = await run(() => api.vaultSetLabel(uid, editLabel.value.trim(), editNotes.value), { context: 'Your keys', noSessionSync: true });
  if (r) {
    editUid.value = null;
    await refreshVault();
  }
}

// ---- Reveal / copy
const revealed = ref<Record<string, { hex: string; left: number }>>({});
let ticker: ReturnType<typeof setInterval> | undefined;
const rk = (uid: string, id: string) => `${uid}/${id}`;
function ensureTicker() {
  if (ticker) return;
  ticker = setInterval(() => {
    const next: Record<string, { hex: string; left: number }> = {};
    for (const [k, v] of Object.entries(revealed.value)) if (v.left === 0) next[k] = v;
    else if (v.left > 1) next[k] = { hex: v.hex, left: v.left - 1 };
    revealed.value = next;
    if (!Object.values(next).some((v) => v.left > 0)) {
      clearInterval(ticker);
      ticker = undefined;
    }
  }, 1000);
}
function maskAll() {
  revealed.value = {};
  if (ticker) clearInterval(ticker);
  ticker = undefined;
}
async function reveal(uid: string, k: VaultKeyMeta) {
  const key = rk(uid, k.id);
  if (revealed.value[key]) {
    const rest = { ...revealed.value };
    delete rest[key];
    revealed.value = rest;
    return;
  }
  const hex = await run(() => api.vaultRevealKey(uid, k.keyNo, k.id), { context: 'Show key', noSessionSync: true });
  if (!hex) return;
  revealed.value = { ...revealed.value, [key]: { hex, left: settings.revealSeconds } };
  if (settings.revealSeconds > 0) ensureTicker();
}
async function copyKey(uid: string, k: VaultKeyMeta) {
  const hex = await run(() => api.vaultRevealKey(uid, k.keyNo, k.id), { context: 'Copy key', noSessionSync: true });
  if (hex && (await copyText(hex))) toast('ok', `${keyLabel(k.keyNo)} copied`, 'Clear the clipboard when done.');
}

// ---- Mark a record active
const promote = ref<{ uid: string; key: VaultKeyMeta } | null>(null);
const promoteBusy = ref(false);
async function confirmPromote() {
  const p = promote.value;
  if (!p) return;
  promoteBusy.value = true;
  try {
    const r = await run(() => api.vaultSetKeyStatus(p.uid, p.key.keyNo, p.key.id, 'active'), {
      context: 'Your keys',
      success: `${keyLabel(p.key.keyNo)} now in use`,
      noSessionSync: true,
    });
    if (r) {
      promote.value = null;
      await refreshVault();
    }
  } finally {
    promoteBusy.value = false;
  }
}
onDeactivated(maskAll);
onBeforeUnmount(maskAll);
watch(unlocked, (u) => {
  if (!u) maskAll();
});

// ---- Add key manually
const addOpen = ref(false);
const addUid = ref('');
const addKeyNo = ref(0);
const addHex = ref('');
const addShow = ref(false);
const addVersion = ref(0);
// Pending by default: an active record retires the slot's current active key,
// and a typo would then make the working key the non-default one.
const addStatus = ref<KeyStatus>('pending');
const addNote = ref('');
const addBusy = ref(false);
const addError = computed(() => {
  if (!/^[0-9A-F]{14}$/.test(normalizeHex(addUid.value))) return 'UID: 14 hex digits';
  if (!/^[0-9A-F]{32}$/.test(normalizeHex(addHex.value))) return 'Key: 32 hex digits';
  if (!Number.isInteger(addVersion.value) || addVersion.value < 0 || addVersion.value > 255) return 'Version: 0..255';
  return null;
});
function startAdd(uid?: string) {
  addUid.value = uid ?? tagUid.value ?? '';
  addKeyNo.value = 0;
  addHex.value = '';
  addShow.value = false;
  addVersion.value = 0;
  addStatus.value = 'pending';
  addNote.value = '';
  addOpen.value = true;
}
async function submitAdd() {
  if (addError.value) return;
  addBusy.value = true;
  try {
    const r = await run(
      () => api.vaultPutKey(normalizeHex(addUid.value), addKeyNo.value, normalizeHex(addHex.value), addVersion.value, addStatus.value, noteForKey(normalizeHex(addHex.value), addNote.value.trim() || null)),
      { context: 'Your keys', success: 'Key saved', noSessionSync: true },
    );
    if (r) {
      addOpen.value = false;
      await refreshVault();
    }
  } finally {
    addHex.value = '';
    addBusy.value = false;
  }
}

const addReplacesActive = computed(() => {
  if (addStatus.value !== 'active') return false;
  const e = app.vaultEntries.find((x) => x.uid === normalizeHex(addUid.value));
  return !!e?.keys.some((k) => k.keyNo === addKeyNo.value && k.status === 'active');
});

/** Plain state of a tag's keys, from its saved master key (filed as factory or not). */
function tagState(e: VaultEntry): { text: string; chip: string } {
  const master = e.keys.find((k) => k.keyNo === 0 && k.status === 'active');
  if (!master) return { text: 'Key 0 not saved', chip: '' };
  return isFactoryRecord(master) ? { text: 'Key 0 factory', chip: 'vbadge-warn' } : { text: 'Key 0 own', chip: 'vbadge-ok' };
}

function fmtDate(iso: string) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
}
/** What is saved for each key slot of a tag: the record in use (or the newest not confirmed), in plain words. */
function slots(e: VaultEntry): { keyNo: number; status: KeyStatus | null; text: string; title: string }[] {
  return [0, 1, 2, 3, 4].map((n) => {
    const ks = e.keys.filter((k) => k.keyNo === n);
    const cur = ks.find((k) => k.status === 'active') ?? [...ks].filter((k) => k.status === 'pending').sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0] ?? null;
    if (!cur) return { keyNo: n, status: null, text: '–', title: `${keyLabel(n)}: nothing saved` };
    const factory = isFactoryRecord(cur) && cur.status === 'active';
    const text = cur.status === 'pending' ? 'pending' : factory ? 'factory' : 'own';
    return { keyNo: n, status: cur.status, text, title: `${keyLabel(n)}: ${STATUS_TEXT[cur.status].toLowerCase()}, version ${cur.version}` };
  });
}

const STATUS_CHIP: Record<KeyStatus, string> = { active: 'vbadge-ok', pending: 'vbadge-warn', retired: '' };
const STATUS_TEXT: Record<KeyStatus, string> = { active: 'in use', pending: 'pending', retired: 'old' };
/** Tags whose key history is shown. */
const history = ref<Record<string, boolean>>({});

async function copyUid(uid: string) {
  if (await copyText(uid)) toast('ok', 'UID copied');
}
</script>

<template>
  <PanelZones class="vault">
    <template #info>
      <dl class="info-dl">
        <dt>Keys file</dt>
        <dd>
          <span class="vbadge" :class="unlocked ? 'vbadge-ok' : ''">
            <LockOpen v-if="unlocked" :size="11" /><Lock v-else :size="11" />
            {{ unlocked ? 'unlocked' : app.vault?.exists ? 'locked' : 'none' }}
          </span>
        </dd>
        <template v-if="app.vault?.path">
          <dt>Path</dt>
          <dd class="mono truncate text-[11.5px]" :title="app.vault.path">{{ app.vault.path }}</dd>
        </template>
        <template v-if="unlocked">
          <dt>Tags</dt>
          <dd>{{ app.vault?.entryCount ?? 0 }}</dd>
          <dt>Auto-lock</dt>
          <dd>{{ app.vault?.autoLockMinutes === 0 ? 'Never' : `${app.vault?.autoLockMinutes ?? 15} min` }}</dd>
        </template>
      </dl>
      <p v-if="isDemo && !unlocked" class="mt-3 text-[12px] text-violet">
        Demo password: <span class="mono font-semibold">demo-password</span>
      </p>

      <template v-if="unlocked">
        <div class="mt-5 mb-2 flex items-center gap-2">
          <div class="relative min-w-0 flex-1">
            <Search :size="14" class="absolute top-2.5 left-2.5 text-subtle" />
            <input v-model="query" class="input pl-8" placeholder="Name or UID" aria-label="Search tags" />
          </div>
          <span class="shrink-0 text-xs text-subtle">{{ filtered.length }} / {{ app.vaultEntries.length }}</span>
        </div>

        <EmptyState v-if="!app.vaultEntries.length" :icon="Nfc" title="No tags" />

        <div class="divide-y divide-line">
          <section v-for="e in filtered" :key="e.uid" class="tag">
            <header class="flex flex-wrap items-start gap-x-2 gap-y-1">
              <div class="min-w-0 flex-1">
                <p class="flex flex-wrap items-center gap-2">
                  <span class="truncate text-[14px] font-semibold">{{ e.label || 'Tag' }}</span>
                  <span v-if="e.uid === tagUid" class="vbadge" style="--bc: var(--c-accent); --bi: var(--c-accent)">on reader</span>
                  <span class="vbadge" :class="tagState(e).chip">{{ tagState(e).text }}</span>
                </p>
                <p class="mt-0.5 text-[12px] text-muted">UID <span class="mono text-fg">{{ spacedHex(e.uid) }}</span></p>
              </div>
              <button class="btn btn-sm btn-icon" title="Copy UID" aria-label="Copy UID" @click="copyUid(e.uid)"><Copy :size="13" /></button>
              <button class="btn btn-sm" @click="startEdit(e)"><Pencil :size="13" /> Edit</button>
              <button class="btn btn-sm" :aria-pressed="!!history[e.uid]" @click="history[e.uid] = !history[e.uid]">History</button>
            </header>

            <form v-if="editUid === e.uid" class="mt-3 grid gap-2.5" @submit.prevent="saveEdit">
              <div>
                <label class="label" :for="`lbl-${e.uid}`">Name</label>
                <input :id="`lbl-${e.uid}`" v-model="editLabel" class="input" />
              </div>
              <div>
                <label class="label" :for="`nts-${e.uid}`">Notes</label>
                <input :id="`nts-${e.uid}`" v-model="editNotes" class="input" />
              </div>
              <div class="flex justify-end gap-2">
                <button type="button" class="btn btn-sm" @click="editUid = null">Cancel</button>
                <button type="submit" class="btn btn-sm btn-primary">Save</button>
              </div>
            </form>
            <p v-else-if="e.notes" class="mt-2 text-[12.5px] text-muted">{{ e.notes }}</p>

            <!-- One slot per key, in the key's colour -->
            <ul class="slots mt-2.5">
              <li v-for="s in slots(e)" :key="s.keyNo" class="slot" :class="s.status ?? 'none'" :style="{ '--kc': keyColor(s.keyNo) }" :title="s.title">
                <span class="block truncate text-[11.5px] font-semibold" :style="{ color: s.status ? keyInk(s.keyNo) : undefined }">{{ keyLabel(s.keyNo) }}</span>
                <span class="block truncate text-[10.5px] text-subtle">{{ s.text }}</span>
              </li>
            </ul>

            <div v-if="history[e.uid]" class="mt-3">
              <p class="mb-2 text-[12px] text-muted">Updated {{ fmtDate(e.updatedAt) }}</p>
              <p v-if="!e.keys.length" class="text-[12px] text-muted">No keys</p>
              <ul class="space-y-2">
                <li v-for="k in keyRows(e)" :key="k.id" class="rec" :style="{ '--kc': keyColor(k.keyNo) }">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="text-[12.5px] font-semibold" :style="{ color: keyInk(k.keyNo) }">{{ keyLabel(k.keyNo) }}</span>
                    <span class="vbadge" :class="STATUS_CHIP[k.status]">{{ STATUS_TEXT[k.status] }}</span>
                    <span class="text-[11px] text-subtle">v{{ k.version }} · {{ fmtDate(k.createdAt) }}</span>
                    <div class="flex-1" />
                    <button v-if="k.status !== 'active'" class="btn btn-sm" @click="promote = { uid: e.uid, key: k }">Use</button>
                  </div>
                  <div class="mt-1 flex items-center gap-1.5">
                    <span class="hex min-w-0 flex-1 truncate" :class="revealed[rk(e.uid, k.id)] ? 'text-fg' : 'text-subtle'">
                      {{ revealed[rk(e.uid, k.id)]?.hex ?? '•'.repeat(32) }}
                    </span>
                    <span v-if="revealed[rk(e.uid, k.id)]?.left" class="text-xs text-muted tabular-nums">{{ revealed[rk(e.uid, k.id)].left }} s</span>
                    <button class="btn btn-sm btn-icon" :aria-label="revealed[rk(e.uid, k.id)] ? `Hide ${keyLabel(k.keyNo)}` : `Show ${keyLabel(k.keyNo)}`" :title="revealed[rk(e.uid, k.id)] ? 'Hide' : 'Show'" @click="reveal(e.uid, k)">
                      <EyeOff v-if="revealed[rk(e.uid, k.id)]" :size="14" />
                      <Eye v-else :size="14" />
                    </button>
                    <button class="btn btn-sm btn-icon" :aria-label="`Copy ${keyLabel(k.keyNo)}`" title="Copy" @click="copyKey(e.uid, k)"><Copy :size="14" /></button>
                  </div>
                  <p v-if="k.note" class="mt-0.5 text-[11.5px] text-muted">{{ k.note }}</p>
                </li>
              </ul>
              <button class="btn btn-sm mt-2" @click="startAdd(e.uid)"><Plus :size="13" /> Add key…</button>
            </div>
          </section>
        </div>
      </template>
    </template>

    <template #actions>
      <div class="flex flex-wrap items-center gap-2">
        <template v-if="unlocked">
          <button class="btn btn-sm" @click="backup"><DatabaseBackup :size="13" /> Back up…</button>
          <button class="btn btn-sm" @click="cpOpen = true"><RectangleEllipsis :size="13" /> Password…</button>
          <button class="btn btn-sm" @click="startAdd()"><Plus :size="13" /> Add key…</button>
          <div class="flex-1" />
          <button class="btn btn-sm btn-primary" @click="lock"><Lock :size="13" /> Lock</button>
        </template>
        <template v-else>
          <button v-if="app.vault?.path && app.vault.exists" class="btn btn-sm btn-primary" @click="openWithPath(app.vault.path)"><LockOpen :size="13" /> Unlock…</button>
          <button class="btn btn-sm" :class="app.vault?.exists ? '' : 'btn-primary'" @click="startOpen"><FolderOpen :size="13" /> Open file…</button>
          <button class="btn btn-sm" @click="startCreate"><FilePlus :size="13" /> New file…</button>
        </template>
      </div>
    </template>
  </PanelZones>

    <ConfirmDialog
      :open="!!promote"
      :title="promote ? `Use ${keyLabel(promote.key.keyNo)}` : ''"
      confirm-label="Use"
      :busy="promoteBusy"
      @close="promote = null"
      @confirm="confirmPromote"
    >
      <p v-if="promote">
        {{ keyLabel(promote.key.keyNo) }} · {{ fmtDate(promote.key.createdAt) }} · <span class="mono">{{ spacedHex(promote.uid) }}</span> → in use; current → old
      </p>
      <p class="mt-2 text-muted">Your keys only · tag unchanged</p>
    </ConfirmDialog>

    <!-- Password -->
    <Modal :open="pwOpen" :title="pwMode === 'create' ? 'Create keys file' : 'Unlock Your keys'" :subtitle="pwPath" size="sm" :persistent="pwBusy" @close="pwOpen = false">
      <form class="space-y-3" @submit.prevent="submitPassword">
        <div>
          <label class="label" for="vpw">{{ pwMode === 'create' ? 'New password' : 'Password' }}</label>
          <input id="vpw" v-model="password" type="password" class="input" autocomplete="off" autofocus />
        </div>
        <div v-if="pwMode === 'create'">
          <label class="label" for="vpw2">Repeat password</label>
          <input id="vpw2" v-model="password2" type="password" class="input" autocomplete="off" />
          <p class="help">Not recoverable.</p>
        </div>
        <p v-if="pwFail && !password" class="field-error">{{ pwFail }}</p>
        <p v-else-if="password && pwError" class="field-error">{{ pwError }}</p>
        <p v-else-if="pwMode === 'create' && password && password.length < 8" class="help text-warn">Short password: 8+ characters recommended</p>
        <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
      </form>
      <template #footer>
        <button class="btn" :disabled="pwBusy" @click="pwOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!!pwError || pwBusy" @click="submitPassword">
          <LoaderCircle v-if="pwBusy" :size="14" class="spin" /> {{ pwMode === 'create' ? 'Create' : 'Unlock' }}
        </button>
      </template>
    </Modal>

    <!-- Change password -->
    <Modal :open="cpOpen" title="Change password" size="sm" :persistent="cpBusy" @close="cpOpen = false">
      <form class="space-y-3" @submit.prevent="changePassword">
        <div>
          <label class="label" for="cp-old">Current password</label>
          <input id="cp-old" v-model="cpOld" type="password" class="input" autocomplete="off" autofocus />
        </div>
        <div>
          <label class="label" for="cp-new">New password</label>
          <input id="cp-new" v-model="cpNew" type="password" class="input" autocomplete="off" />
        </div>
        <div>
          <label class="label" for="cp-new2">Repeat new password</label>
          <input id="cp-new2" v-model="cpNew2" type="password" class="input" autocomplete="off" />
        </div>
        <p class="help"><span class="mono">.bak</span> re-encrypted · earlier backups keep the old password</p>
        <p v-if="cpFail && !cpOld" class="field-error">{{ cpFail }}</p>
        <p v-else-if="cpOld && cpNew && cpError" class="field-error">{{ cpError }}</p>
        <p v-else-if="cpNew && cpNew.length < 8" class="help text-warn">Short password: 8+ characters recommended</p>
        <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
      </form>
      <template #footer>
        <button class="btn" :disabled="cpBusy" @click="cpOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!!cpError || cpBusy" @click="changePassword">
          <LoaderCircle v-if="cpBusy" :size="14" class="spin" /> Change password
        </button>
      </template>
    </Modal>

    <!-- Add key -->
    <Modal :open="addOpen" title="Add key" subtitle="Your keys only · tag unchanged" size="md" :persistent="addBusy" @close="addOpen = false">
      <form class="space-y-3" @submit.prevent="submitAdd">
        <div class="grid grid-cols-[1fr_120px] gap-3">
          <div>
            <label class="label" for="add-uid">Tag UID</label>
            <input id="add-uid" v-model="addUid" class="input mono" placeholder="14 hex" spellcheck="false" />
          </div>
          <div>
            <label class="label" for="add-no">Key</label>
            <select id="add-no" v-model.number="addKeyNo" class="select">
              <option v-for="n in 5" :key="n" :value="n - 1">{{ keyLabel(n - 1) }}</option>
            </select>
          </div>
        </div>
        <div>
          <label class="label" for="add-hex">Value</label>
          <div class="relative">
            <input id="add-hex" v-model="addHex" :type="addShow ? 'text' : 'password'" class="input mono pr-9" placeholder="32 hex" autocomplete="off" spellcheck="false" />
            <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="addShow ? 'Hide key' : 'Show key'" @click="addShow = !addShow">
              <EyeOff v-if="addShow" :size="14" /><Eye v-else :size="14" />
            </button>
          </div>
        </div>
        <div class="grid grid-cols-[120px_140px_1fr] gap-3">
          <div>
            <label class="label" for="add-ver">Version</label>
            <input id="add-ver" v-model.number="addVersion" type="number" min="0" max="255" class="input mono" />
          </div>
          <div>
            <label class="label" for="add-status">State</label>
            <select id="add-status" v-model="addStatus" class="select">
              <option value="active">In use</option>
              <option value="pending">Pending</option>
              <option value="retired">Old</option>
            </select>
          </div>
          <div>
            <label class="label" for="add-note">Note</label>
            <input id="add-note" v-model="addNote" class="input" />
          </div>
        </div>
        <p v-if="addReplacesActive" class="banner banner-warn py-2 text-xs">
          Replaces the {{ keyLabel(addKeyNo) }} in use · prefer Pending
        </p>
        
        <p v-if="(addUid || addHex) && addError" class="field-error">{{ addError }}</p>
        <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
      </form>
      <template #footer>
        <button class="btn" :disabled="addBusy" @click="addOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!!addError || addBusy" @click="submitAdd">
          <LoaderCircle v-if="addBusy" :size="14" class="spin" /> Save key
        </button>
      </template>
    </Modal>
</template>

<style scoped>
.tag {
  padding: 12px 0;
}
.slots {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 6px;
}
.slot {
  min-width: 0;
  padding: 1px 0 1px 8px;
  box-shadow: inset 3px 0 0 var(--kc);
}
.slot.pending {
  box-shadow: inset 3px 0 0 color-mix(in srgb, var(--kc) 50%, transparent);
}
.slot.none {
  box-shadow: inset 3px 0 0 var(--c-border-strong);
}
.rec {
  padding-left: 9px;
  box-shadow: inset 3px 0 0 var(--kc);
}
</style>
