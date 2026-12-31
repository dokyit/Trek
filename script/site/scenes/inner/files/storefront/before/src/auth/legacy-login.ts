export function legacyLogin(email: string, password: string) {
  return fetch("/login", { method: "POST", body: JSON.stringify({ email, password }) });
}
