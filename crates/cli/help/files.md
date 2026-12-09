# factum help files

    /usr/share/factum/             from the package; never edit (updates overwrite it)
      defaults/config.toml         every setting, commented
      defaults/agent.toml          what your agent does alone and what it asks
      countries/<cc>.toml          VAT rates, withholdings and mentions per country
      mentions.toml  formats.toml  expense-categories.toml  texts/  template/  hooks/  exporters/

    ~/.config/factum/              yours and your AI's; never overwritten by updates
      config.toml                  only the settings you change (incl. [pdf])  · help config, help template
      agent.toml                   only the rules you change                  · help agents
      taxes.d/<cc>.toml            a country's rates or mentions, key by key   · help countries
      taxes.d/mentions.toml        legal mentions per language                · help taxes
      formats.toml                 numbers and dates per language             · help pdf
      expense-categories.toml      your categories (replaces the list)        · help expenses
      texts/reminder-<n>.<lang>.md reminder texts (replace them)              · help reminders
      texts/send.<lang>.md         the email that goes with an invoice        · help reminders
      template/i18n/<lang>.toml    words on the PDF, key by key               · help template
      i18n/<lang>.toml             words in the window, key by key            · help languages
      template/invoice.typ         your template, after `template eject`      · help template
      fonts/                       your fonts for the PDF (.ttf, .otf)        · help template
      assets/                      your logo (`issuer set --logo`)
      hooks/<event>.d/             scripts after an event                     · help hooks
      exporters/<name>             your adviser's format                      · help exporters

    ~/.local/share/factum/         your data; change it only through factum
      factum.db                    SQLite database
      pdf/<year>/                  issued PDFs, frozen
      backups/                     automatic copies (before every schema update)
      demo/factum.db               sample data from `factum demo`, separate from yours

A commented starting point for any of your files: `factum config sample` (lists them).
After changing anything: `factum check`. Every change to data is in the history: `factum log`.
