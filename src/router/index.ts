import { createRouter, createWebHashHistory } from "vue-router";
import Operador from "@/views/Operador.vue";

const routes = [
  { path: "/", name: "Operador", component: Operador },
  {
    path: "/playlists",
    name: "Playlists",
    component: () => import("@/views/Playlists.vue"),
  },
  {
    path: "/schedule",
    name: "Schedule",
    component: () => import("@/views/Schedule.vue"),
  },
  {
    path: "/settings",
    name: "Settings",
    component: () => import("@/views/Settings.vue"),
  },
  {
    path: "/logs",
    name: "Logs",
    component: () => import("@/views/Logs.vue"),
  },
  // Compatibilidad: /library ahora apunta a Operador.
  { path: "/library", redirect: "/" },
  {
    path: "/:pathMatch(.*)*",
    redirect: "/",
  },
];

const router = createRouter({
  history: createWebHashHistory(),
  routes,
});

export default router;
