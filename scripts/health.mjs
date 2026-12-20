const url = "https://tempo-clock.mynameistito.workers.dev/health";
const [id, secret] = process.env.TEMPO_ACCESS.split(":");
if (!id.endsWith(".access") || !secret) throw new Error("Missing Access credential");
const denied = await fetch(url, {redirect:"manual"});
if (denied.status !== 401) throw new Error("Expected Cloudflare Access to deny public requests");
const response = await fetch(url, {redirect:"manual", headers:{
  "CF-Access-Client-Id": id, "CF-Access-Client-Secret":secret
}});
if(!response.ok) throw new Error("Authenticated health failed with status "+response.status);
const {protocol,schema}=await response.json();
if (protocol!==1 || schema!==1) throw new Error("Unexpected protocol or database version");
console.log("Access rejected anonymous traffic. Private Worker and SQLite health passed.");
