---
title: Change the console's name and logo
description: Give the web console your own name, logo, browser title and sign-in message, and go back to the defaults.
sidebar:
  order: 3.3
---

This guide replaces "Orbyn Forge" and its logo in the web console with your
own. The logo is also the icon of the browser tab.

## Before you begin

- You need `system.update` on the platform (the **Platform admin** role) and
  an MFA-verified session, unless MFA is turned off for the server.
- Everyone who can open the console sees the branding, also before they sign
  in. Leave out anything that is not public.

## Set the branding

1. Open **Admin → Settings** and select the **Branding** tab.
2. To change the logo, click **Upload**, or drop an image on the logo box. Use
   a square PNG, JPEG, WebP, GIF or SVG. The console scales every type except
   SVG down to 128 pixels; an SVG may be at most 190 KB.
3. Fill in the texts:

   | Field | Shown | Longest | Default |
   | --- | --- | --- | --- |
   | **App name** | In the sidebar and on the sign-in page | 40 characters | `Orbyn Forge` |
   | **Tagline** | Under the name in the sidebar | 60 characters | `control plane` |
   | **Browser title** | On the browser tab and in new bookmarks | 60 characters | The app name |
   | **Sign-in message** | Under the name on the sign-in page | 120 characters | `Sign in to your control plane` |

4. Check the **Preview** card, then click **Save**.

An empty field uses its default.

## Verify

Reload the console. The browser tab, the sidebar and the sign-in page show the
new name and logo. Other people see them the next time they load the console.

## Go back to the defaults

- One text: click **Default** above the field, then **Save**.
- Only the logo: click **Use the default logo**, then **Save**.
- Everything: click **Reset to default** and confirm. The uploaded logo is
  deleted.

## What keeps the Forge name

Emails, the `forge` CLI, the version at the bottom of the console, passkey
prompts and the terminal pop-out window still say Forge.

## Next steps

- [Set up system email](/docs/guides/system-email/)
- [REST API: branding](/docs/reference/rest-api/#branding)
