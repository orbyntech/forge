---
title: Change the name and logo
description: Give the web console and its emails your own name and logo, set the browser title and sign-in message, and go back to the defaults.
sidebar:
  order: 3.3
---

This guide replaces "Orbyn Forge" and its logo in the web console and in emails
with your own. The logo is also the icon of the browser tab.

## Before you begin

- You need `system.update` on the platform (the **Platform admin** role) and
  an MFA-verified session, unless MFA is turned off for the server.
- Everyone who can open the console sees the branding, also before they sign
  in, and so does everyone who gets its emails. Leave out anything that is not public.

## Set the branding

1. Open **Admin → Settings** and select the **Branding** tab.
2. To change the logo, click **Upload**, or drop an image on the logo box. Use
   a square PNG, JPEG, WebP, GIF or SVG. The console scales every type except
   SVG down to 128 pixels; an SVG may be at most 190 KB.
3. Fill in the texts:

   | Field | Shown | Longest | Default |
   | --- | --- | --- | --- |
   | **App name** | In the sidebar, on the sign-in page and in emails | 40 characters | `Orbyn Forge` |
   | **Tagline** | Under the name in the sidebar | 60 characters | `control plane` |
   | **Browser title** | On the browser tab and in new bookmarks | 60 characters | The app name |
   | **Sign-in message** | Under the name on the sign-in page | 120 characters | `Sign in to your control plane` |

4. Check the **Preview** card, then click **Save**.

An empty field uses its default.

## Verify

Reload the console. The browser tab, the sidebar and the sign-in page show the
new name and logo. Other people see them the next time they load the console.

To check the emails, send a test message under
[**Settings → System email**](/docs/guides/system-email/).

## Emails

Alert, password reset, password changed and test emails show the app name and
the logo from the next message on. Mail apps do not show SVG, so the console
also stores your logo as a small PNG when you upload it. If the page says
**Emails show only the app name**, the logo is an SVG or WebP
without that PNG, such as one from an older version: upload it again.

The sender's name and the subject prefix are settings of the
[system email](/docs/guides/system-email/) and of each alert channel.

## Go back to the defaults

- One text: click **Default** above the field, then **Save**.
- Only the logo: click **Use the default logo**, then **Save**.
- Everything: click **Reset to default** and confirm. The uploaded logo is
  deleted.

## What keeps the Forge name

The `forge` CLI, the version at the bottom of the console, passkey
prompts, the terminal pop-out window, and webhook and Slack messages still say
Forge.

## Next steps

- [Set up system email](/docs/guides/system-email/)
- [REST API: branding](/docs/reference/rest-api/#branding)
