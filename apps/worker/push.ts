import { SignJWT, importPKCS8 } from "jose";
interface Service {
  client_email: string;
  project_id: string;
  private_key: string;
}
export async function hintDevices(account: string, devices: string[]) {
  if (!devices.length) return;
  const service: Service = JSON.parse(account);
  const audience = "https://oauth2.googleapis.com/token";
  const key = await importPKCS8(service.private_key, "RS256");
  const assertion = await new SignJWT({
    scope: "https://www.googleapis.com/auth/firebase.messaging",
  })
    .setProtectedHeader({ alg: "RS256" })
    .setIssuer(service.client_email)
    .setAudience(audience)
    .setIssuedAt()
    .setExpirationTime("10m")
    .sign(key);
  const auth = await fetch(audience, {
    method: "POST",
    body: new URLSearchParams({
      grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer",
      assertion,
    }),
  });
  if (!auth.ok) throw new Error("FCM authorization unavailable");
  const { access_token } = await auth.json<{ access_token: string }>();
  await Promise.all(
    devices.map(async (token) => {
      const response = await fetch(
        "https://fcm.googleapis.com/v1/projects/" +
          encodeURIComponent(service.project_id) +
          "/messages:send",
        {
          method: "POST",
          headers: {
            authorization: "Bearer " + access_token,
            "content-type": "application/json",
          },
          body: JSON.stringify({
            message: {
              token,
              data: { hint: "refresh" },
              android: {
                priority: "normal",
                collapse_key: "tempo",
                ttl: "3600s",
              },
            },
          }),
        }
      );
      if (!response.ok) throw new Error("FCM hint rejected");
    })
  );
}
