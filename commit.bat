@echo off
cd /d "F:\App\llmccpGui"
git add .
git commit -m "feat: add mmproj support, fix exit handling, model name cleanup"
git push origin main
pause
