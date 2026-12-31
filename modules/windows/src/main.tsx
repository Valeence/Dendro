import { mountModule } from '@dendro/components/ModulePage';
import { App } from './App';
import './styles/windows.css';

mountModule({ id: 'windows', title: { fr: 'Fenêtres', en: 'Windows' }, Page: App });
