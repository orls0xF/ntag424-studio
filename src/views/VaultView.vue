<script setup lang="ts">
// Your keys (the vault): create/open/lock the encrypted keys file, one card per
// tag (name, serial number, whether it is protected with your own keys). The
// per-key history (version, status, reveal auto re-masked after 20 s, copy,
// mark a record active) and adding keys by hand stay behind "Show key history
// (advanced)", so a non-expert sees one plain row per tag. Also change the
// password and back up.
import { computed, onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
import {
  Copy, DatabaseBackup, Eye, EyeOff, FilePlus, FolderOpen, KeyRound, LoaderCircle, Lock, LockOpen, Pencil, Plus, Search,
} from '@lucide/vue';
import * as api from '../lib/api';
import type { KeyStatus, VaultEntry, VaultKeyMeta } from '../lib/types';
import { isDemo } from '../lib/bridge';
import { copyText } from '../lib/clipboard';
import { normalizeHex } from '../lib/hex';
import { pickBackupPath, pickVaultToCreate, pickVaultToOpen } from '../lib/dialogs';
import { app, refreshVault, run, tagUid } from '../state/app';
import { toast } from '../state/toasts';
import CopyButton from '../components/CopyButton.vue';
import Explain from '../components/Explain.vue';
import EmptyState from '../components/EmptyState.vue';
import Modal from '../components/Modal.vue';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import Disclosure from './tasks/read-write-check/Disclosure.vue';
import { keyColor, keyInk, keyLabel } from '../chip/keys';

const REVEAL_SECONDS = 20;

const unlocked = computed(() => !!app.vault?.unlocked);

// ---- Create / open
const pwOpen = ref(false);
const pwMode = ref<'create' | 'open'>('open');
const pwPath = ref('');
const password = ref('');
const password2 = ref('');
const pwBusy = ref(false);
const pwError = computed(() => {
  if (pwMode.value === 'open') return password.value ? null : 'Enter the password.';
  if (password.value.length < 8) return 'Use at least 8 characters.';
  if (password.value !== password2.value) return 'The passwords do not match.';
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
  try {
    const pw = password.value;
    const s = await run(() => (pwMode.value === 'create' ? api.vaultCreate(pwPath.value, pw) : api.vaultOpen(pwPath.value, pw)), {
      context: 'Your keys',
      success: pwMode.value === 'create' ? 'Keys file created' : 'Your keys are unlocked',
      noSessionSync: true,
    });
    if (s) {
      pwOpen.value = false;
      await refreshVault();
    }
  } finally {
    password.value = '';
    password2.value = '';
    pwBusy.value = false;
  }
}

async function lock() {
  maskAll();
  await run(() => api.vaultLock(), { success: 'Your keys are locked', noSessionSync: true });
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
const cpError = computed(() => {
  if (!cpOld.value) return 'Enter the current password.';
  if (cpNew.value.length < 8) return 'Use at least 8 characters.';
  if (cpNew.value !== cpNew2.value) return 'The new passwords do not match.';
  return null;
});
async function changePassword() {
  if (cpError.value) return;
  cpBusy.value = true;
  try {
    const s = await run(() => api.vaultChangePassword(cpOld.value, cpNew.value), { context: 'Change password', success: 'Password changed', noSessionSync: true });
    if (s) cpOpen.value = false;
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
    for (const [k, v] of Object.entries(revealed.value)) if (v.left > 1) next[k] = { hex: v.hex, left: v.left - 1 };
    revealed.value = next;
    if (!Object.keys(next).length) {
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
  revealed.value = { ...revealed.value, [key]: { hex, left: REVEAL_SECONDS } };
  ensureTicker();
}
async function copyKey(uid: string, k: VaultKeyMeta) {
  const hex = await run(() => api.vaultRevealKey(uid, k.keyNo, k.id), { context: 'Copy key', noSessionSync: true });
  if (hex && (await copyText(hex))) toast('ok', `${keyLabel(k.keyNo)} copied`, 'The clipboard now holds a secret key: clear it when you are done.');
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
      success: `The app now uses this saved ${keyLabel(p.key.keyNo).toLowerCase()}`,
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
  if (!/^[0-9A-F]{14}$/.test(normalizeHex(addUid.value))) return 'The serial number must be 7 bytes (14 hex digits).';
  if (!/^[0-9A-F]{32}$/.test(normalizeHex(addHex.value))) return 'The key must be 16 bytes (32 hex digits).';
  if (!Number.isInteger(addVersion.value) || addVersion.value < 0 || addVersion.value > 255) return 'The version must be 0..255.';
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
      () => api.vaultPutKey(normalizeHex(addUid.value), addKeyNo.value, normalizeHex(addHex.value), addVersion.value, addStatus.value, addNote.value.trim() || null),
      { context: 'Your keys', success: 'Key saved in your keys file', noSessionSync: true },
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

/** Plain state of a tag's keys, from its saved master key: a version-0 key is the factory key filed earlier. */
function tagState(e: VaultEntry): { text: string; chip: string } {
  const master = e.keys.find((k) => k.keyNo === 0 && k.status === 'active');
  if (!master) return { text: 'Master key not saved', chip: 'chip-neutral' };
  return master.version > 0 ? { text: 'Protected with your keys', chip: 'chip-ok' } : { text: 'Factory keys', chip: 'chip-warn' };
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
    if (!cur) return { keyNo: n, status: null, text: 'Not saved', title: `${keyLabel(n)}: nothing saved` };
    const factory = cur.version === 0 && cur.status === 'active';
    const text = cur.status === 'pending' ? 'Not confirmed' : factory ? 'Factory' : 'Yours';
    return { keyNo: n, status: cur.status, text, title: `${keyLabel(n)}: ${STATUS_TEXT[cur.status].toLowerCase()}, version ${cur.version}` };
  });
}

const STATUS_CHIP: Record<KeyStatus, string> = { active: 'chip-ok', pending: 'chip-warn', retired: 'chip-neutral' };
const STATUS_TEXT: Record<KeyStatus, string> = { active: 'In use', pending: 'Not confirmed', retired: 'Old' };
</script>

<template>
  <div class="vault">
    <!-- The keys file -->
    <section class="hero" :class="unlocked ? 'open' : ''">
      <div class="flex items-start gap-3.5">
        <div class="safe" :class="unlocked ? 'open' : ''">
          <LockOpen v-if="unlocked" :size="20" />
          <Lock v-else :size="20" />
        </div>
        <div class="min-w-0 flex-1">
          <p class="text-[14px] font-semibold">
            <Explain term="vault">Your keys file</Explain>
            <span class="state" :class="unlocked ? 'on' : ''">{{ unlocked ? 'Unlocked' : app.vault?.exists ? 'Locked' : 'Not created yet' }}</span>
          </p>
          <p class="mt-1 text-[12.5px] text-muted">
            The keys of your tags, encrypted with your password on this computer. The password is never stored. A key is shown only when you ask,
            and hidden again after {{ REVEAL_SECONDS }} seconds.
          </p>
          <p v-if="app.vault?.path" class="mono mt-2 truncate text-[11.5px] text-subtle" :title="app.vault.path">{{ app.vault.path }}</p>
          <p v-if="unlocked" class="mt-0.5 text-[11.5px] text-subtle">
            {{ app.vault?.entryCount ?? 0 }} {{ (app.vault?.entryCount ?? 0) === 1 ? 'tag' : 'tags' }} · locks itself after {{ app.vault?.autoLockMinutes ?? 15 }} minutes without use
          </p>
        </div>
      </div>
      <div class="mt-3.5 flex flex-wrap items-center gap-2">
        <template v-if="unlocked">
          <button class="btn btn-sm" @click="backup"><DatabaseBackup :size="13" /> Back up…</button>
          <button class="btn btn-sm" @click="cpOpen = true"><KeyRound :size="13" /> Change password</button>
          <div class="flex-1" />
          <button class="btn btn-sm btn-primary" @click="lock"><Lock :size="13" /> Lock</button>
        </template>
        <template v-else>
          <button v-if="app.vault?.path && app.vault.exists" class="btn btn-sm btn-primary" @click="openWithPath(app.vault.path)"><LockOpen :size="13" /> Unlock…</button>
          <button class="btn btn-sm" :class="app.vault?.exists ? '' : 'btn-primary'" @click="startOpen"><FolderOpen :size="13" /> Open a keys file…</button>
          <button class="btn btn-sm" @click="startCreate"><FilePlus :size="13" /> Create a new one…</button>
        </template>
      </div>
      <p v-if="isDemo && !unlocked" class="mt-3 text-[12px] text-violet">
        Demo: the password of the sample keys file is <span class="mono font-semibold">demo-password</span>.
      </p>
    </section>

    <template v-if="unlocked">
      <div class="mt-5 mb-3 flex items-center gap-2">
        <div class="relative min-w-0 flex-1">
          <Search :size="14" class="absolute top-2.5 left-2.5 text-subtle" />
          <input v-model="query" class="input pl-8" placeholder="Search by name or serial number" aria-label="Search your tags" />
        </div>
        <span class="shrink-0 text-xs text-subtle">{{ filtered.length }} of {{ app.vaultEntries.length }}</span>
      </div>

      <EmptyState v-if="!app.vaultEntries.length" :icon="KeyRound" title="No tags yet" text="A tag appears here when you protect it with your own keys (click a key on the chip, then “Protect with new keys”)." />

      <div class="space-y-3">
        <section v-for="e in filtered" :key="e.uid" class="tag" :class="{ here: e.uid === tagUid }">
          <header class="flex flex-wrap items-start gap-x-3 gap-y-1">
            <div class="min-w-0 flex-1">
              <p class="flex flex-wrap items-center gap-2">
                <span class="truncate text-[14px] font-semibold">{{ e.label || 'Tag' }}</span>
                <span v-if="e.uid === tagUid" class="chip chip-accent h-5">On the reader</span>
                <span class="chip h-5" :class="tagState(e).chip">{{ tagState(e).text }}</span>
              </p>
              <p class="mt-0.5 flex items-center gap-1 text-[12px] text-muted">
                Serial number <span class="mono text-fg">{{ e.uid }}</span>
                <CopyButton :value="e.uid" label="Copy serial number" />
              </p>
            </div>
            <button class="btn btn-ghost btn-sm" @click="startEdit(e)"><Pencil :size="13" /> Name and notes</button>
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
          <ul class="slots mt-3">
            <li v-for="s in slots(e)" :key="s.keyNo" class="slot" :class="s.status ?? 'none'" :style="{ '--kc': keyColor(s.keyNo) }" :title="s.title">
              <span class="dot" />
              <span class="min-w-0">
                <span class="block truncate text-[11.5px] font-semibold" :style="{ color: s.status ? keyInk(s.keyNo) : undefined }">{{ keyLabel(s.keyNo) }}</span>
                <span class="block truncate text-[10.5px] text-subtle">{{ s.text }}</span>
              </span>
            </li>
          </ul>

          <div class="mt-3">
            <Disclosure label="Show saved keys (advanced)">
              <p class="mb-2 text-[12px] text-muted">
                Every key ever saved for this tag. “In use” is the one the app tries; older ones are kept as history. Updated {{ fmtDate(e.updatedAt) }}.
              </p>
              <p v-if="!e.keys.length" class="text-[12px] text-muted">No keys saved.</p>
              <ul class="space-y-1.5">
                <li v-for="k in keyRows(e)" :key="k.id" class="rec" :style="{ '--kc': keyColor(k.keyNo) }">
                  <div class="flex flex-wrap items-center gap-2">
                    <span class="dot" />
                    <span class="text-[12.5px] font-semibold" :style="{ color: keyInk(k.keyNo) }">{{ keyLabel(k.keyNo) }}</span>
                    <span class="chip h-5" :class="STATUS_CHIP[k.status]">{{ STATUS_TEXT[k.status] }}</span>
                    <span class="text-[11px] text-subtle">version {{ k.version }} · {{ fmtDate(k.createdAt) }}</span>
                    <div class="flex-1" />
                    <button v-if="k.status !== 'active'" class="btn btn-ghost btn-sm" @click="promote = { uid: e.uid, key: k }">Use this one</button>
                  </div>
                  <div class="mt-1 flex items-center gap-1">
                    <span class="hex min-w-0 flex-1 truncate" :class="revealed[rk(e.uid, k.id)] ? 'text-fg' : 'text-subtle'">
                      {{ revealed[rk(e.uid, k.id)]?.hex ?? '•'.repeat(32) }}
                    </span>
                    <span v-if="revealed[rk(e.uid, k.id)]" class="text-xs text-muted tabular-nums">{{ revealed[rk(e.uid, k.id)].left }} s</span>
                    <button class="btn btn-ghost btn-sm btn-icon" :aria-label="revealed[rk(e.uid, k.id)] ? `Hide ${keyLabel(k.keyNo)}` : `Show ${keyLabel(k.keyNo)}`" :title="revealed[rk(e.uid, k.id)] ? 'Hide' : 'Show'" @click="reveal(e.uid, k)">
                      <EyeOff v-if="revealed[rk(e.uid, k.id)]" :size="14" />
                      <Eye v-else :size="14" />
                    </button>
                    <button class="btn btn-ghost btn-sm btn-icon" :aria-label="`Copy ${keyLabel(k.keyNo)}`" title="Copy" @click="copyKey(e.uid, k)"><Copy :size="14" /></button>
                  </div>
                  <p v-if="k.note" class="mt-0.5 text-[11.5px] text-muted">{{ k.note }}</p>
                </li>
              </ul>
              <button class="btn btn-ghost btn-sm mt-2 -ml-2" @click="startAdd(e.uid)"><Plus :size="13" /> Add a key by hand…</button>
            </Disclosure>
          </div>
        </section>
      </div>

      <button class="btn btn-ghost btn-sm mt-3 -ml-2" @click="startAdd()"><Plus :size="13" /> Add a key by hand, for another tag (advanced)…</button>
    </template>

    <ConfirmDialog
      :open="!!promote"
      :title="promote ? `Use this saved ${keyLabel(promote.key.keyNo).toLowerCase()}?` : ''"
      confirm-label="Use this one"
      :busy="promoteBusy"
      @close="promote = null"
      @confirm="confirmPromote"
    >
      <p v-if="promote">
        The {{ keyLabel(promote.key.keyNo).toLowerCase() }} saved on {{ fmtDate(promote.key.createdAt) }} for the tag with serial number
        <span class="mono">{{ promote.uid }}</span> becomes the one the app uses. The one in use now is kept as an old key.
      </p>
      <p class="mt-3 text-muted">
        Nothing is sent to the tag. Do this only if you are sure the tag holds this key: with the wrong one, the guided tasks fail and each try
        counts as a <Explain term="wrong try">wrong try</Explain>.
      </p>
    </ConfirmDialog>

    <!-- Password -->
    <Modal :open="pwOpen" :title="pwMode === 'create' ? 'Create a keys file' : 'Unlock your keys'" :subtitle="pwPath" size="sm" :persistent="pwBusy" @close="pwOpen = false">
      <form class="space-y-3" @submit.prevent="submitPassword">
        <div>
          <label class="label" for="vpw">{{ pwMode === 'create' ? 'New password' : 'Password' }}</label>
          <input id="vpw" v-model="password" type="password" class="input" autocomplete="off" autofocus />
        </div>
        <div v-if="pwMode === 'create'">
          <label class="label" for="vpw2">Repeat password</label>
          <input id="vpw2" v-model="password2" type="password" class="input" autocomplete="off" />
          <p class="help">There is no recovery: if you forget this password, the keys in the file are lost.</p>
        </div>
        <p v-if="password && pwError" class="field-error">{{ pwError }}</p>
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
    <Modal :open="cpOpen" title="Change the password" size="sm" :persistent="cpBusy" @close="cpOpen = false">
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
        <p class="help">
          The automatic <span class="mono">.bak</span> copy next to the keys file is re-encrypted too. Backups you made earlier with Back up still open
          with the old password: delete them if it may have leaked.
        </p>
        <p v-if="cpOld && cpNew && cpError" class="field-error">{{ cpError }}</p>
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
    <Modal :open="addOpen" title="Add a key by hand" subtitle="Saves a key you already know, for example from another system. Nothing is sent to the tag." size="md" :persistent="addBusy" @close="addOpen = false">
      <form class="space-y-3" @submit.prevent="submitAdd">
        <div class="grid grid-cols-[1fr_120px] gap-3">
          <div>
            <label class="label" for="add-uid">Serial number of the tag</label>
            <input id="add-uid" v-model="addUid" class="input mono" placeholder="14 hex digits" spellcheck="false" />
          </div>
          <div>
            <label class="label" for="add-no">Key</label>
            <select id="add-no" v-model.number="addKeyNo" class="select">
              <option v-for="n in 5" :key="n" :value="n - 1">{{ keyLabel(n - 1) }}</option>
            </select>
          </div>
        </div>
        <div>
          <label class="label" for="add-hex">Key value</label>
          <div class="relative">
            <input id="add-hex" v-model="addHex" :type="addShow ? 'text' : 'password'" class="input mono pr-9" placeholder="32 hex digits" autocomplete="off" spellcheck="false" />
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
              <option value="pending">Not confirmed</option>
              <option value="retired">Old</option>
            </select>
          </div>
          <div>
            <label class="label" for="add-note">Note</label>
            <input id="add-note" v-model="addNote" class="input" />
          </div>
        </div>
        <p v-if="addReplacesActive" class="banner banner-warn py-2 text-xs">
          The {{ keyLabel(addKeyNo).toLowerCase() }} in use for this tag becomes an old key, and the app tries this one from now on. Save it as
          not confirmed unless you are sure it is the key on the tag.
        </p>
        <p v-else-if="addStatus === 'pending'" class="help">A key that is not confirmed is kept, and can be marked “In use” later.</p>
        <p v-if="(addUid || addHex) && addError" class="field-error">{{ addError }}</p>
        <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
      </form>
      <template #footer>
        <button class="btn" :disabled="addBusy" @click="addOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!!addError || addBusy" @click="submitAdd">
          <LoaderCircle v-if="addBusy" :size="14" class="spin" /> Save the key
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.hero {
  padding: 16px;
  border-radius: 14px;
  border: 1px solid var(--c-border);
  background:
    radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--key-0) 9%, transparent), transparent 55%),
    var(--c-surface);
}
.hero.open {
  border-color: color-mix(in srgb, var(--c-ok) 30%, var(--c-border));
}
.safe {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 44px;
  height: 44px;
  flex-shrink: 0;
  border-radius: 12px;
  color: var(--key-0-ink);
  background: linear-gradient(160deg, color-mix(in srgb, var(--gold-1) 28%, transparent), color-mix(in srgb, var(--gold-2) 18%, transparent));
  border: 1px solid color-mix(in srgb, var(--key-0) 40%, transparent);
}
.safe.open {
  color: var(--c-ok);
  background: var(--c-ok-soft);
  border-color: color-mix(in srgb, var(--c-ok) 35%, transparent);
}
.state {
  margin-left: 8px;
  padding: 1px 8px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 650;
  color: var(--c-muted);
  border: 1px solid var(--c-border);
  vertical-align: 1px;
}
.state.on {
  color: var(--c-ok);
  border-color: color-mix(in srgb, var(--c-ok) 35%, transparent);
  background: var(--c-ok-soft);
}
.tag {
  padding: 14px;
  border-radius: 14px;
  border: 1px solid var(--c-border);
  background: var(--c-surface);
}
.tag.here {
  border-color: color-mix(in srgb, var(--c-accent) 45%, var(--c-border));
}
.slots {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 6px;
}
.slot {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  padding: 6px 8px;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--kc) 30%, transparent);
  background: color-mix(in srgb, var(--kc) 8%, transparent);
}
.slot.pending {
  border-style: dashed;
}
.slot.none {
  border-color: var(--c-border);
  background: transparent;
}
.slot.none .dot {
  background: transparent;
  box-shadow: inset 0 0 0 1.5px var(--c-border-strong);
}
.dot {
  width: 9px;
  height: 9px;
  flex-shrink: 0;
  border-radius: 99px;
  background: var(--kc);
}
.rec {
  padding: 8px 10px;
  border-radius: 10px;
  border: 1px solid var(--c-border);
  border-left: 3px solid var(--kc);
  background: var(--c-surface-2);
}
</style>
