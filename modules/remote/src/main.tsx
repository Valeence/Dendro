import { mountModule } from '@dendro/components/ModulePage';
import { App } from './App';
import './styles/remote.css';

mountModule({ id: 'remote', title: { fr: 'Accès distant', en: 'Remote access' }, Page: App });
