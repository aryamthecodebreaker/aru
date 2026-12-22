# winget

`make.mjs` writes the winget manifest for a published release, using the installer's address and the hash from that release's `SHA256SUMS.txt`.

The first submission, on a Windows PC signed in to the maintainer's GitHub account:

```powershell
winget install Microsoft.WingetCreate
node packaging/winget/make.mjs
wingetcreate submit winget-manifests\<version>
```

`wingetcreate` opens a pull request on [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). Microsoft's bot then asks for its contributor agreement once, as a comment on that pull request.

Aru updates itself, so a listing that is a few versions behind still leaves people on the latest one. The **winget manifest** workflow validates the manifest, installs Aru from it on a clean Windows machine and removes it again.
