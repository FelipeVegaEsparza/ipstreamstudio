import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";

let permissionGranted: Promise<boolean> | null = null;

async function ensurePermission(): Promise<boolean> {
  if (!permissionGranted) {
    permissionGranted = (async () => {
      try {
        return (await isPermissionGranted()) || (await requestPermission()) === "granted";
      } catch {
        return false;
      }
    })();
  }
  return permissionGranted;
}

export async function notifyError(title: string, body: string): Promise<void> {
  if (!(await ensurePermission())) return;
  try {
    await sendNotification({ title, body });
  } catch {
    return;
  }
}

export async function notifyInfo(title: string, body: string): Promise<void> {
  if (!(await ensurePermission())) return;
  try {
    await sendNotification({ title, body });
  } catch {
    return;
  }
}
