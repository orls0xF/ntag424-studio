<script setup lang="ts">
// Vault: create/open/lock the encrypted key vault, list entries by UID with
// labels and notes, per-key status and version, reveal (auto re-masked after
// 20 s) and copy keys, add keys manually, change the password and back up.
import { computed, onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
import {
  Copy, DatabaseBackup, Eye, EyeOff, FilePlus, FolderOpen, KeyRound, LoaderCircle, Lock, LockOpen, Pencil, Plus, Search, Vault,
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
import EmptyState from '../components/EmptyState.vue';
import Modal from '../components/Modal.vue';
import PageHeader from '../components/PageHeader.vue';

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
      context: 'Vault',
      success: pwMode.value === 'create' ? 'Vault created' : 'Vault unlocked',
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
  await run(() => api.vaultLock(), { success: 'Vault locked', noSessionSync: true });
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

/** Rows grouped by key number, current key first; marks the row reveal/copy applies to. */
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
  const r = await run(() => api.vaultSetLabel(uid, editLabel.value.trim(), editNotes.value), { context: 'Vault', noSessionSync: true });
  if (r) {
    editUid.value = null;
    await refreshVault();
  }
}

// ---- Reveal / copy
const revealed = ref<Record<string, { hex: string; left: number }>>({});
let ticker: ReturnType<typeof setInterval> | undefined;
const rk = (uid: string, n: number) => `${uid}/${n}`;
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
async function reveal(uid: string, n: number) {
  const k = rk(uid, n);
  if (revealed.value[k]) {
    const rest = { ...revealed.value };
    delete rest[k];
    revealed.value = rest;
    return;
  }
  const hex = await run(() => api.vaultRevealKey(uid, n), { context: 'Reveal key', noSessionSync: true });
  if (!hex) return;
  revealed.value = { ...revealed.value, [k]: { hex, left: REVEAL_SECONDS } };
  ensureTicker();
}
async function copyKey(uid: string, n: number) {
  const hex = await run(() => api.vaultRevealKey(uid, n), { context: 'Copy key', noSessionSync: true });
  if (hex && (await copyText(hex))) toast('ok', `Key ${n} copied`, 'The clipboard now holds key material: clear it when done.');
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
const addStatus = ref<KeyStatus>('active');
const addNote = ref('');
const addBusy = ref(false);
const addError = computed(() => {
  if (!/^[0-9A-F]{14}$/.test(normalizeHex(addUid.value))) return 'The UID must be 7 bytes (14 hex digits).';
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
  addStatus.value = 'active';
  addNote.value = '';
  addOpen.value = true;
}
async function submitAdd() {
  if (addError.value) return;
  addBusy.value = true;
  try {
    const r = await run(
      () => api.vaultPutKey(normalizeHex(addUid.value), addKeyNo.value, normalizeHex(addHex.value), addVersion.value, addStatus.value, addNote.value.trim() || null),
      { context: 'Vault', success: 'Key stored in the vault', noSessionSync: true },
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

function fmtDate(iso: string) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
}
const STATUS_CHIP: Record<KeyStatus, string> = { active: 'chip-ok', pending: 'chip-warn', retired: 'chip-neutral' };
</script>

<template>
  <div>
    <PageHeader title="Vault" subtitle="Encrypted key store (Argon2id + AES-256-GCM). Keys are only revealed on request and re-masked after 20 seconds.">
      <template v-if="unlocked">
        <button class="btn" @click="startAdd()"><Plus :size="14" /> Add key</button>
        <button class="btn" @click="backup"><DatabaseBackup :size="14" /> Back up…</button>
        <button class="btn" @click="cpOpen = true"><KeyRound :size="14" /> Change password</button>
        <button class="btn btn-primary" @click="lock"><Lock :size="14" /> Lock</button>
      </template>
      <template v-else>
        <button class="btn" @click="startCreate"><FilePlus :size="14" /> Create…</button>
        <button class="btn btn-primary" @click="startOpen"><FolderOpen :size="14" /> Open…</button>
      </template>
    </PageHeader>

    <section class="card mb-4">
      <div class="card-body flex flex-wrap items-center gap-x-8 gap-y-3">
        <div class="flex items-center gap-3">
          <div class="flex size-10 items-center justify-center rounded-xl" :class="unlocked ? 'bg-ok-soft text-ok' : 'bg-surface-3 text-muted'">
            <LockOpen v-if="unlocked" :size="18" />
            <Lock v-else :size="18" />
          </div>
          <div>
            <p class="font-semibold">{{ unlocked ? 'Unlocked' : app.vault?.exists ? 'Locked' : 'No vault' }}</p>
            <p class="text-xs text-muted">{{ unlocked ? `Auto-locks after ${app.vault?.autoLockMinutes ?? 15} minutes idle` : 'Keys cannot be saved or used until it is unlocked' }}</p>
          </div>
        </div>
        <dl class="dl flex-1">
          <dt>File</dt>
          <dd class="mono truncate">{{ app.vault?.path ?? 'none selected' }}</dd>
          <template v-if="unlocked">
            <dt>Entries</dt>
            <dd>{{ app.vault?.entryCount ?? 0 }}</dd>
          </template>
        </dl>
        <button v-if="!unlocked && app.vault?.path && app.vault.exists" class="btn" @click="openWithPath(app.vault.path)">
          <LockOpen :size="14" /> Unlock this vault
        </button>
      </div>
      <p v-if="isDemo && !unlocked" class="border-t border-line px-4 py-2 text-xs text-violet">
        Demo mode: the sample vault password is <span class="mono font-semibold">demo-password</span>.
      </p>
    </section>

    <EmptyState v-if="!unlocked" :icon="Vault" title="The vault is locked" text="Open an existing vault or create a new one to store and use tag keys. The password is never stored.">
      <button class="btn" @click="startCreate"><FilePlus :size="14" /> Create…</button>
      <button class="btn btn-primary" @click="startOpen"><FolderOpen :size="14" /> Open…</button>
    </EmptyState>

    <template v-else>
      <div class="mb-3 flex items-center gap-3">
        <div class="relative w-80">
          <Search :size="14" class="absolute top-2.5 left-2.5 text-subtle" />
          <input v-model="query" class="input pl-8" placeholder="Search UID, label or notes" aria-label="Search vault" />
        </div>
        <span class="text-xs text-subtle">{{ filtered.length }} of {{ app.vaultEntries.length }} entries</span>
      </div>
      <EmptyState v-if="!app.vaultEntries.length" :icon="KeyRound" title="No entries yet" text="Keys are added automatically when you change a key with the vault unlocked, or manually with Add key." />
      <div class="space-y-4">
        <section v-for="e in filtered" :key="e.uid" class="card">
          <div class="card-header">
            <div class="flex min-w-0 items-center gap-2">
              <span class="mono text-[14px] font-semibold">{{ e.uid }}</span>
              <CopyButton :value="e.uid" label="Copy UID" />
              <span v-if="e.uid === tagUid" class="chip chip-accent">On the reader</span>
              <span v-if="e.label && editUid !== e.uid" class="truncate font-medium text-muted">· {{ e.label }}</span>
            </div>
            <div class="flex items-center gap-2">
              <span class="text-xs text-subtle">Updated {{ fmtDate(e.updatedAt) }}</span>
              <button class="btn btn-ghost btn-sm" @click="startAdd(e.uid)"><Plus :size="13" /> Key</button>
              <button class="btn btn-ghost btn-sm" @click="startEdit(e)"><Pencil :size="13" /> Edit</button>
            </div>
          </div>
          <div class="card-body space-y-3">
            <form v-if="editUid === e.uid" class="grid grid-cols-[1fr_2fr_auto] items-end gap-3" @submit.prevent="saveEdit">
              <div>
                <label class="label" :for="`lbl-${e.uid}`">Label</label>
                <input :id="`lbl-${e.uid}`" v-model="editLabel" class="input" />
              </div>
              <div>
                <label class="label" :for="`nts-${e.uid}`">Notes</label>
                <input :id="`nts-${e.uid}`" v-model="editNotes" class="input" />
              </div>
              <div class="flex gap-2">
                <button type="button" class="btn" @click="editUid = null">Cancel</button>
                <button type="submit" class="btn btn-primary">Save</button>
              </div>
            </form>
            <p v-else-if="e.notes" class="text-muted">{{ e.notes }}</p>

            <div class="overflow-hidden rounded-lg border border-line">
              <table class="tbl">
                <thead>
                  <tr class="bg-surface-2">
                    <th class="w-16">Key</th>
                    <th class="w-20">Version</th>
                    <th class="w-24">Status</th>
                    <th>Value</th>
                    <th class="w-40">Created</th>
                    <th>Note</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-if="!e.keys.length"><td colspan="6" class="text-center text-muted">No keys stored.</td></tr>
                  <tr v-for="k in keyRows(e)" :key="`${k.keyNo}-${k.createdAt}-${k.status}`" :class="k.current ? '' : 'opacity-60'">
                    <td class="font-medium">Key {{ k.keyNo }}</td>
                    <td class="mono">{{ k.version }}</td>
                    <td><span class="chip" :class="STATUS_CHIP[k.status]">{{ k.status }}</span></td>
                    <td>
                      <div v-if="k.current" class="flex items-center gap-1">
                        <span class="hex min-w-[17rem]" :class="revealed[rk(e.uid, k.keyNo)] ? 'text-fg' : 'text-subtle'">
                          {{ revealed[rk(e.uid, k.keyNo)]?.hex ?? '•'.repeat(32) }}
                        </span>
                        <button class="btn btn-ghost btn-sm btn-icon" :aria-label="revealed[rk(e.uid, k.keyNo)] ? 'Hide key' : 'Reveal key'" @click="reveal(e.uid, k.keyNo)">
                          <EyeOff v-if="revealed[rk(e.uid, k.keyNo)]" :size="14" />
                          <Eye v-else :size="14" />
                        </button>
                        <button class="btn btn-ghost btn-sm btn-icon" aria-label="Copy key" title="Copy key" @click="copyKey(e.uid, k.keyNo)"><Copy :size="14" /></button>
                        <span v-if="revealed[rk(e.uid, k.keyNo)]" class="text-xs text-subtle tabular-nums">{{ revealed[rk(e.uid, k.keyNo)].left }} s</span>
                      </div>
                      <span v-else class="text-xs text-subtle">{{ k.status === 'retired' ? 'history' : 'superseded' }}</span>
                    </td>
                    <td class="text-xs text-muted">{{ fmtDate(k.createdAt) }}</td>
                    <td class="text-xs text-muted">{{ k.note ?? '' }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </section>
      </div>
    </template>

    <!-- Password -->
    <Modal :open="pwOpen" :title="pwMode === 'create' ? 'Create vault' : 'Unlock vault'" :subtitle="pwPath" size="sm" :persistent="pwBusy" @close="pwOpen = false">
      <form class="space-y-3" @submit.prevent="submitPassword">
        <div>
          <label class="label" for="vpw">{{ pwMode === 'create' ? 'New password' : 'Password' }}</label>
          <input id="vpw" v-model="password" type="password" class="input" autocomplete="off" autofocus />
        </div>
        <div v-if="pwMode === 'create'">
          <label class="label" for="vpw2">Repeat password</label>
          <input id="vpw2" v-model="password2" type="password" class="input" autocomplete="off" />
          <p class="help">There is no recovery: if you forget this password, the keys in the vault are lost.</p>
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
    <Modal :open="cpOpen" title="Change vault password" size="sm" :persistent="cpBusy" @close="cpOpen = false">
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
    <Modal :open="addOpen" title="Add key to the vault" subtitle="Stores a key you already know, e.g. from another system." size="md" :persistent="addBusy" @close="addOpen = false">
      <form class="space-y-3" @submit.prevent="submitAdd">
        <div class="grid grid-cols-[1fr_120px] gap-3">
          <div>
            <label class="label" for="add-uid">UID</label>
            <input id="add-uid" v-model="addUid" class="input mono" placeholder="14 hex digits" spellcheck="false" />
          </div>
          <div>
            <label class="label" for="add-no">Key</label>
            <select id="add-no" v-model.number="addKeyNo" class="select">
              <option v-for="n in 5" :key="n" :value="n - 1">Key {{ n - 1 }}</option>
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
            <label class="label" for="add-status">Status</label>
            <select id="add-status" v-model="addStatus" class="select">
              <option value="active">active</option>
              <option value="pending">pending</option>
              <option value="retired">retired</option>
            </select>
          </div>
          <div>
            <label class="label" for="add-note">Note</label>
            <input id="add-note" v-model="addNote" class="input" />
          </div>
        </div>
        <p v-if="addStatus === 'active'" class="help">An existing active key for this slot becomes retired.</p>
        <p v-if="(addUid || addHex) && addError" class="field-error">{{ addError }}</p>
        <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
      </form>
      <template #footer>
        <button class="btn" :disabled="addBusy" @click="addOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!!addError || addBusy" @click="submitAdd">
          <LoaderCircle v-if="addBusy" :size="14" class="spin" /> Store key
        </button>
      </template>
    </Modal>
  </div>
</template>
