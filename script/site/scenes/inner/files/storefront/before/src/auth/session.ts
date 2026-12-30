export async function startSession(who: { email: string; password: string }) {
  const answer = await fetch("/session", { method: "POST", body: JSON.stringify(who) });
  return answer.json();
}
