<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { usePlaylistsStore } from "@/stores/playlists";
import type { ScheduleEvent } from "@/types/api";

const playlistsStore = usePlaylistsStore();
const events = ref<ScheduleEvent[]>([]);
const form = ref({
  name: "",
  event_type: "playlist" as ScheduleEvent["event_type"],
  target_id: null as number | null,
  start_date: new Date().toISOString().slice(0, 10),
  start_time: "12:00",
  end_time: "",
  repeat_type: "none" as ScheduleEvent["repeat_type"],
  days_of_week: "",
  queue_mode: "append" as ScheduleEvent["queue_mode"],
  enabled: true,
});

const repeatLabels: Record<string, string> = {
  none: "Una vez", daily: "Diario", weekly: "Semanal", monthly: "Mensual",
};

async function load() {
  try {
    events.value = await invoke<ScheduleEvent[]>("get_schedule_events");
  } catch (e) {
    console.error("load events:", e);
  }
  await playlistsStore.fetchAll();
}

async function create() {
  if (!form.value.name.trim()) return;
  const start = `${form.value.start_date}T${form.value.start_time}:00`;
  try {
    await invoke<number>("create_schedule_event", {
      name: form.value.name,
      eventType: form.value.event_type,
      targetId: form.value.event_type === "playlist" ? form.value.target_id : null,
      startTime: start,
      endTime: form.value.end_time ? `${form.value.start_date}T${form.value.end_time}:00` : null,
      daysOfWeek: form.value.repeat_type === "weekly" ? form.value.days_of_week : null,
      repeatType: form.value.repeat_type,
      queueMode: form.value.queue_mode,
      enabled: form.value.enabled,
    });
    form.value.name = "";
    await load();
  } catch (e) {
    console.error("create event:", e);
  }
}

async function remove(id: number) {
  try {
    await invoke("delete_schedule_event", { id });
    await load();
  } catch (e) {
    console.error("remove event:", e);
  }
}

onMounted(load);
</script>

<template>
  <div class="schedule-page" style="animation:fadeUp 0.3s ease-out">
    <h1>Programación</h1>
    <div class="two-col">
      <div class="card">
        <h2>Nuevo evento</h2>
        <div class="event-form">
          <label>Nombre <input v-model="form.name" placeholder="Ej: Matutino" /></label>
          <label>Tipo
            <select v-model="form.event_type">
              <option value="playlist">Reproducir lista</option>
              <option value="ad">Cuña / Spot</option>
              <option value="jingle">Jingle / ID</option>
              <option value="news">Informativo</option>
            </select>
          </label>
          <label v-if="form.event_type === 'playlist'">Lista destino
            <select v-model.number="form.target_id">
              <option :value="null">Seleccionar...</option>
              <option v-for="pl in playlistsStore.playlists" :key="pl.id" :value="pl.id">{{ pl.name }}</option>
            </select>
          </label>
          <label>Fecha <input v-model="form.start_date" type="date" /></label>
          <label>Hora inicio <input v-model="form.start_time" type="time" /></label>
          <label>Hora fin (opcional) <input v-model="form.end_time" type="time" /></label>
          <label>Repetir
            <select v-model="form.repeat_type">
              <option value="none">Una vez</option>
              <option value="daily">Diario</option>
              <option value="weekly">Semanal</option>
              <option value="monthly">Mensual</option>
            </select>
          </label>
          <label v-if="form.repeat_type === 'weekly'">Días (1=Lun..7=Dom)
            <input v-model="form.days_of_week" placeholder="1,3,5" />
          </label>
          <label v-if="form.event_type === 'playlist'">Modo de cola
            <select v-model="form.queue_mode">
              <option value="append">Agregar al final de la cola</option>
              <option value="replace">Reemplazar la cola</option>
            </select>
          </label>
          <button class="btn-uniform" style="margin-top:0.25rem" @click="create" :disabled="!form.name.trim()">
            Crear evento
          </button>
        </div>
      </div>

      <div class="card">
        <h2>Eventos ({{ events.length }})</h2>
        <div v-if="events.length === 0" class="empty-state">Sin eventos programados.</div>
        <div v-for="ev in events" :key="ev.id" class="event-row">
          <div class="ev-info">
            <strong>{{ ev.name }}</strong>
            <span class="ev-tag">{{ ev.event_type }}</span>
            <span class="ev-time">{{ ev.start_time.replace("T", " ") }}</span>
            <span class="ev-tag">{{ repeatLabels[ev.repeat_type] || ev.repeat_type }}</span>
          </div>
          <div class="ev-actions">
            <span class="badge" :class="ev.enabled ? 'badge-on' : 'badge-off'">{{ ev.enabled ? "ON" : "OFF" }}</span>
            <button class="btn-uniform danger compact" @click="remove(ev.id)">✕</button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.two-col { display: grid; grid-template-columns: 1fr 1fr; gap: 0.75rem; align-items: start; }
.event-form { display: flex; flex-direction: column; gap: 0.55rem; }
.event-row { display: flex; justify-content: space-between; align-items: center; padding: 0.5rem 0; border-bottom: 1px solid var(--border); }
.event-row:last-child { border-bottom: none; }
.ev-info { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
.ev-info strong { font-size: 0.85rem; }
.ev-tag { font-size: 0.68rem; padding: 0.05rem 0.4rem; border-radius: 3px; background: var(--bg-hover); color: var(--text-muted); }
.ev-time { font-size: 0.78rem; color: var(--text-muted); }
.ev-actions { display: flex; align-items: center; gap: 0.4rem; }
</style>
