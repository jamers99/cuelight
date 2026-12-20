; Let phones and tablets on a Private network reach the app (TCP 7700).
; The installer runs as administrator (installMode perMachine), which netsh
; needs. Any old rule is removed first so reinstalling doesn't stack them.
; Wi-Fi that Windows marks as Public still blocks phones.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="Cuelight"'
  Pop $0
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="Cuelight" dir=in action=allow protocol=TCP localport=7700 profile=private'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="Cuelight"'
  Pop $0
!macroend
