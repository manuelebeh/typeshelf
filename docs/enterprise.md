# Managed settings

An organisation can impose some of Typeshelf's settings. An imposed setting shows the value
given, its field is locked ("Managed by your organization"), and the backend enforces the ones
that matter (updates, Google Fonts, the plugin API, plugin installation). Typeshelf reads the
policy when it starts: restart it after a change.

## Keys

| Key | Value | Setting |
|---|---|---|
| `updateCheck` | yes/no | Check for updates (no also refuses installing one) |
| `google` | yes/no | Google Fonts (no refuses every Google download) |
| `googleCjk` | yes/no | Chinese, Japanese and Korean families of Google Fonts |
| `plugins` | yes/no | The plugin API, which lets plugins activate fonts |
| `pluginsGoogle` | yes/no | Plugins may fetch missing fonts from Google Fonts |
| `pluginsFamily` | yes/no | Activate the whole family when a document asks for one style |
| `pluginsAsk` | yes/no | Ask before activating when a document opens |
| `pluginInstall` | yes/no | Installing plugins from the settings (no refuses it) |
| `copyOnImport` | yes/no | Copy fonts into the library when importing |
| `folderCollections` | yes/no | Make a collection of each imported folder |
| `blockWebFonts` | yes/no | Keep web-font folders and browser caches out |
| `trayKeep` | yes/no | Keep Typeshelf in the menu bar when the window is closed (needs the menu bar icon) |
| `fontFormat` | `any`, `otf` or `ttf` | Preferred format of a font that exists in several |
| `language` | `auto`, or a language code: `en`, `fr`, `de`, `es-ES`, `es-419`, `it`, `nl`, `pl`, `pt-BR`, `tr`, `ru`, `uk`, `ja`, `ko`, `zh-Hans`, `zh-Hant` | Language of the interface |

Yes/no accepts `true`/`false`, `1`/`0` and `yes`/`no`. A value that is not valid for its key, and
any other key, is ignored.

## macOS

A configuration profile (MDM) with a `com.apple.ManagedClient.preferences` payload for the
domain `dev.typeshelf.app`. Only preferences a profile *forces* count: the person's own
preferences are not a policy.

```xml
<key>PayloadContent</key>
<array>
  <dict>
    <key>PayloadType</key><string>com.apple.ManagedClient.preferences</string>
    <key>PayloadUUID</key><string>REPLACE-WITH-A-UUID</string>
    <key>PayloadIdentifier</key><string>dev.typeshelf.app.policy</string>
    <key>PayloadVersion</key><integer>1</integer>
    <key>PayloadContent</key>
    <dict>
      <key>dev.typeshelf.app</key>
      <dict>
        <key>Forced</key>
        <array>
          <dict>
            <key>mcx_preference_settings</key>
            <dict>
              <key>google</key><false/>
              <key>updateCheck</key><false/>
              <key>fontFormat</key><string>otf</string>
            </dict>
          </dict>
        </array>
      </dict>
    </dict>
  </dict>
</array>
```

## Windows

Values under `HKEY_LOCAL_MACHINE\Software\Policies\Typeshelf` (they win) or
`HKEY_CURRENT_USER\Software\Policies\Typeshelf`: `REG_DWORD` (0 or 1) for yes/no, `REG_SZ` for
the others.

```reg
Windows Registry Editor Version 5.00

[HKEY_LOCAL_MACHINE\Software\Policies\Typeshelf]
"google"=dword:00000000
"updateCheck"=dword:00000000
"fontFormat"="otf"
```

## Linux

`/etc/typeshelf/policy.json`, an object of the keys above:

```json
{ "google": false, "updateCheck": false, "fontFormat": "otf" }
```

## Not covered

Shared libraries to open at start are not managed yet.
